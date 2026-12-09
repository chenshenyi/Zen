//! 看 USB 線有沒有接著電腦：`/sys/class/power_supply/` 底下 `type` 是 `USB` 的資料夾的 `online`。
//!
//! 不是 0 就是接著（Sage 接 Mac 時是 2，不是 1；`events::usb_online`）。
//! 不定時輪詢：等核心的 uevent（netlink `NETLINK_KOBJECT_UEVENT`），電源有變化（`SUBSYSTEM=power_supply`）才重讀；
//! 另外每 `FALLBACK` 重讀一次，萬一這台的驅動沒送 uevent 也不會一直看不到。開不了 netlink 時退回每秒讀一次。
//! 變了才送 `Input::Usb`；一開始的狀態不送（從電腦退出、Zen 重新開起來時線可能還接著，不要馬上又問）。
//! 每次變化把各電源的 `online` 與電池的 `status` 寫進記錄檔（實機確認充電器與電腦怎麼分）。

use std::fs;
use std::mem;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use crate::base::log::warn;
use crate::device::events::{is_power_event, usb_online};
use crate::input::Input;

const POWER_SUPPLY: &str = "/sys/class/power_supply";
/// 開不了 netlink 時多久讀一次
const INTERVAL: Duration = Duration::from_secs(1);
/// 等 uevent 時最久多久重讀一次（毫秒）
const FALLBACK: i32 = 30_000;
/// netlink 的群組：核心送出的 uevent
const KERNEL_EVENTS: u32 = 1;

/// 開一個收核心 uevent 的 netlink socket
#[expect(unsafe_code, reason = "socket、bind 是 C 介面")]
fn uevent_socket() -> Option<OwnedFd> {
    // SAFETY: 只傳常數；回傳值檢查過才包成 OwnedFd（之後由它關閉）
    let raw =
        unsafe { libc::socket(libc::AF_NETLINK, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, libc::NETLINK_KOBJECT_UEVENT) };
    if raw < 0 {
        return None;
    }
    // SAFETY: raw 是剛開好、沒有別人持有的檔案描述元
    let socket = unsafe { OwnedFd::from_raw_fd(raw) };
    // SAFETY: sockaddr_nl 全部是整數欄位，全 0 是有效值
    let mut address: libc::sockaddr_nl = unsafe { mem::zeroed() };
    address.nl_family = u16::try_from(libc::AF_NETLINK).ok()?;
    address.nl_groups = KERNEL_EVENTS;
    let size = u32::try_from(size_of::<libc::sockaddr_nl>()).ok()?;
    // SAFETY: 傳的是有效的 sockaddr_nl 與它的大小
    let bound = unsafe { libc::bind(socket.as_raw_fd(), (&raw const address).cast(), size) };
    (bound == 0).then_some(socket)
}

/// 等下一個電源的 uevent，最多 `FALLBACK`；別的 uevent 讀掉、繼續等
#[expect(unsafe_code, reason = "poll、recv 是 C 介面")]
fn wait_power_event(socket: &OwnedFd) {
    let mut buffer = [0_u8; 4096];
    loop {
        let mut descriptor = libc::pollfd { fd: socket.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: 傳一個有效的 pollfd，數量 1
        if unsafe { libc::poll(&raw mut descriptor, 1, FALLBACK) } <= 0 {
            return;
        }
        // SAFETY: buffer 可寫、長度正確
        let read = unsafe { libc::recv(socket.as_raw_fd(), buffer.as_mut_ptr().cast(), buffer.len(), 0) };
        let Ok(length) = usize::try_from(read) else { return };
        if is_power_event(buffer.get(..length).unwrap_or_default()) {
            return;
        }
    }
}

fn read(folder: &Path, name: &str) -> String {
    fs::read_to_string(folder.join(name)).unwrap_or_default().trim().to_owned()
}

/// 各電源的類型、`online` 與 `status`，給記錄檔
fn report(folders: &[PathBuf]) -> String {
    folders
        .iter()
        .map(|folder| {
            let name = folder.file_name().unwrap_or_default().to_string_lossy();
            format!(
                "{name}（{}）online={} status={}",
                read(folder, "type"),
                read(folder, "online"),
                read(folder, "status")
            )
        })
        .collect::<Vec<_>>()
        .join("、")
}

/// 開始看 USB 線；找不到 USB 電源時只寫記錄檔（選單裡的「連線到電腦」還是能用）
pub fn spawn(sender: &Sender<Input>) {
    let mut folders: Vec<PathBuf> = fs::read_dir(POWER_SUPPLY)
        .map_or_default(|entries| entries.filter_map(|entry| entry.ok().map(|entry| entry.path())).collect());
    folders.sort();
    let Some(usb) = folders.iter().find(|folder| read(folder, "type") == "USB" && folder.join("online").exists())
    else {
        warn(&format!("USB：{POWER_SUPPLY} 底下沒有 USB 電源，接上電腦時不會詢問"));
        return;
    };
    let usb = usb.clone();
    let sender = sender.clone();
    thread::spawn(move || {
        let mut online = usb_online(&read(&usb, "online"));
        let socket = uevent_socket();
        let how = if socket.is_some() { "等 uevent" } else { "開不了 netlink，每秒讀一次" };
        warn(&format!("USB：{}（{how}），一開始 {}", usb.display(), report(&folders)));
        loop {
            match &socket {
                Some(socket) => wait_power_event(socket),
                None => thread::sleep(INTERVAL),
            }
            let now = usb_online(&read(&usb, "online"));
            if now == online {
                continue;
            }
            online = now;
            warn(&format!("USB：{}；{}", if now { "接上" } else { "拔掉" }, report(&folders)));
            if sender.send(Input::Usb(now)).is_err() {
                return;
            }
        }
    });
}
