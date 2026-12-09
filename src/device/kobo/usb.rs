//! 看 USB 線有沒有接著電腦：`/sys/class/power_supply/` 底下 `type` 是 `USB` 的資料夾的 `online`。
//!
//! 不是 0 就是接著（Sage 接 Mac 時是 2，不是 1；`events::usb_online`）。
//! 每秒讀一次，變了才送 `Input::Usb`；一開始的狀態不送（從電腦退出、Zen 重新開起來時線可能還接著，不要馬上又問）。
//! 每次變化把各電源的 `online` 與電池的 `status` 寫進記錄檔（實機確認充電器與電腦怎麼分）。

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::Duration;

use crate::base::log::warn;
use crate::device::events::usb_online;
use crate::input::Input;

const POWER_SUPPLY: &str = "/sys/class/power_supply";
const INTERVAL: Duration = Duration::from_secs(1);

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
        warn(&format!("USB：{}，一開始 {}", usb.display(), report(&folders)));
        loop {
            thread::sleep(INTERVAL);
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
