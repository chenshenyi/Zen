//! 讀輸入裝置：每個裝置一條執行緒，解碼後送進同一個通道。觸控那條每 0.1 秒醒一次，
//! 把沒接回的筆「抬起」送出。裝置依回報的功能找（`discovery`），見 `docs/hardware.md`「找輸入裝置」。
//! 選到的裝置、面板範圍與開頭幾筆觸控事件寫進記錄檔。

use std::fs::{self, File};
use std::io::Read;
use std::mem;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::base::log::warn;
use crate::device::discovery::{self, Device};
use crate::device::events::{
    ABS_MT_POSITION_X, ABS_MT_POSITION_Y, EVENT_SIZE, RawEvent, Touches, Transform, buttons_flipped, key, parse, scale,
};
use crate::input::Input;

/// 讀不到 `/proc/bus/input/devices` 時才用的固定路徑
const TOUCH: [&str; 2] = ["/dev/input/by-path/platform-0-0010-event", "/dev/input/event1"];
const BUTTONS: [&str; 2] = ["/dev/input/by-path/platform-gpio-keys-event", "/dev/input/event0"];
const POWER: [&str; 3] = [
    "/dev/input/by-path/platform-bd71828-pwrkey.6.auto-event",
    "/dev/input/by-path/platform-bd71828-pwrkey.4.auto-event",
    "/dev/input/by-path/platform-bd71828-pwrkey-event",
];
/// 有任一個就讀的按鍵：翻頁、電源、皮套
const KEYS: [u16; 5] = [193, 194, 116, 59, 35];
/// 開頭這麼多筆觸控事件寫進記錄檔（實機除錯用）
const LOGGED_EVENTS: usize = 20;
/// 第一次出現筆之後，這麼多筆原始事件寫進記錄檔（看懸停、壓力怎麼回報）
const LOGGED_PEN_EVENTS: usize = 80;
const TOOL_TYPE: u16 = 0x37;
const TOOL_PEN: i32 = 1;
/// 筆抬起、等著看會不會接回時，觸控執行緒多久醒來一次（毫秒）；其他時候一直等到有輸入
const WAKE_MILLISECONDS: i32 = 100;

/// 開好的輸入裝置與記錄檔用的名稱
type Opened = (File, String);

fn first_existing(paths: &[&str]) -> Option<Opened> {
    let path = paths.iter().find(|path| Path::new(path).exists())?;
    let file = File::open(path).map_err(|error| warn(&format!("開不了 {path}：{error}"))).ok()?;
    Some((file, (*path).to_owned()))
}

fn open(device: &Device) -> Option<Opened> {
    let path = device.path();
    let file = File::open(&path).map_err(|error| warn(&format!("開不了 {path}：{error}"))).ok()?;
    Some((file, format!("{}（{path}）", device.name)))
}

/// 觸控面板與按鍵裝置；先依 `/proc/bus/input/devices` 回報的功能找，找不到才用固定路徑
fn find_devices() -> (Option<Opened>, Vec<Opened>) {
    let devices =
        fs::read_to_string("/proc/bus/input/devices").map_or_default(|text| discovery::parse(&text, usize::BITS));
    let touch = devices.iter().find(|device| device.has_absolute(ABS_MT_POSITION_X));
    let keys: Vec<_> = devices
        .iter()
        .filter(|device| Some(*device) != touch && KEYS.iter().any(|code| device.has_key(*code)))
        .filter_map(open)
        .collect();
    let touch = touch.and_then(open).or_else(|| first_existing(&TOUCH));
    if keys.is_empty() {
        return (touch, [&BUTTONS[..], &POWER[..]].into_iter().filter_map(first_existing).collect());
    }
    (touch, keys)
}

/// 面板某一軸的最大值（`EVIOCGABS`）；讀不到時是 0
#[expect(unsafe_code, reason = "ioctl 是 C 介面")]
fn maximum(file: &File, code: u16) -> i32 {
    // EVIOCGABS(code)：_IOR('E', 0x40 + code, struct input_absinfo)，結構是 6 個 i32
    let request = (0x8018_4540_u32 | u32::from(code)).cast_signed();
    let mut info = [0_i32; 6];
    // SAFETY: 傳一個 24 位元組、可寫的緩衝區，大小跟請求編碼的一樣
    let result = unsafe { libc::ioctl(file.as_raw_fd(), request, info.as_mut_ptr()) };
    if result < 0 { 0 } else { info[2] }
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |duration| duration.as_secs_f64())
}

/// 等裝置有資料，最多 `milliseconds`（-1 是一直等）；回傳有沒有資料
#[expect(unsafe_code, reason = "poll 是 C 介面")]
fn wait_readable(file: &File, milliseconds: i32) -> bool {
    let mut descriptor = libc::pollfd { fd: file.as_raw_fd(), events: libc::POLLIN, revents: 0 };
    // SAFETY: 傳一個有效的 pollfd，數量 1
    let ready = unsafe { libc::poll(&raw mut descriptor, 1, milliseconds) };
    ready > 0
}

fn read_event(file: &mut File) -> Option<RawEvent> {
    let mut bytes = [0_u8; EVENT_SIZE];
    file.read_exact(&mut bytes).ok()?;
    Some(parse(&bytes))
}

/// 驅動的旋轉值換成觸控座標轉換（寬高跟著方向）
const fn transform(rotation: u8, (width, height): (i32, i32), scale: (f32, f32)) -> Transform {
    if rotation % 2 == 1 {
        Transform { rotation, width, height, scale }
    } else {
        Transform { rotation, width: height, height: width, scale }
    }
}

/// 開始讀所有輸入裝置；`rotation` 是驅動的旋轉值（主執行緒轉向時更新），`portrait` 是直式寬高
pub fn spawn(sender: &Sender<Input>, rotation: &Arc<AtomicU8>, portrait: (i32, i32)) {
    let (touch, keys) = find_devices();
    if let Some((mut file, label)) = touch {
        // 面板的 X 對到直式的高、Y 對到直式的寬（見 docs/hardware.md「觸控與手寫筆」）
        let (x, y) = (maximum(&file, ABS_MT_POSITION_X), maximum(&file, ABS_MT_POSITION_Y));
        warn(&format!("觸控：{label}，面板範圍 X 0～{x}、Y 0～{y}"));
        let scale = (scale(x, portrait.1), scale(y, portrait.0));
        let (sender, rotation) = (sender.clone(), Arc::clone(rotation));
        thread::spawn(move || {
            let mut touches = Touches::default();
            let mut output = Vec::new();
            let mut logged = 0;
            // 還要記幾筆筆的原始事件；筆出現之前是 None
            let mut pen_left: Option<usize> = None;
            loop {
                // 沒有等著定案的筆時一直等（-1），不定時醒來：閒著時這條執行緒不耗電
                let wait = if touches.waiting() { WAKE_MILLISECONDS } else { -1 };
                if wait_readable(&file, wait) {
                    let Some(event) = read_event(&mut file) else {
                        warn("觸控面板讀不到資料，停止讀取");
                        break;
                    };
                    if logged < LOGGED_EVENTS {
                        logged += 1;
                        warn(&format!("觸控事件 {} {:#x} {}", event.kind, event.code, event.value));
                    }
                    if pen_left.is_none() && event.code == TOOL_TYPE && event.value == TOOL_PEN {
                        pen_left = Some(LOGGED_PEN_EVENTS);
                    }
                    if let Some(left) = pen_left.as_mut().filter(|left| **left > 0) {
                        *left -= 1;
                        warn(&format!("筆事件 {:.3} {} {:#x} {}", event.time, event.kind, event.code, event.value));
                    }
                    touches.feed(event, transform(rotation.load(Ordering::Relaxed), portrait, scale), &mut output);
                } else {
                    touches.flush(now(), &mut output);
                }
                for input in mem::take(&mut output) {
                    if logged < LOGGED_EVENTS {
                        warn(&format!("觸控輸入 {input:?}"));
                    }
                    if sender.send(input).is_err() {
                        return;
                    }
                }
            }
        });
    } else {
        warn("找不到觸控面板");
    }
    for (mut file, label) in keys {
        warn(&format!("按鍵：{label}"));
        let (sender, rotation) = (sender.clone(), Arc::clone(rotation));
        thread::spawn(move || {
            while let Some(event) = read_event(&mut file) {
                let flip = buttons_flipped(rotation.load(Ordering::Relaxed));
                if let Some(input) = key(event, flip)
                    && sender.send(input).is_err()
                {
                    return;
                }
            }
        });
    }
}
