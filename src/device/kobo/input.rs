//! 讀輸入裝置：每個裝置一條執行緒，解碼後送進同一個通道。觸控那條每 0.1 秒醒一次，
//! 把沒接回的筆「抬起」送出。裝置依回報的功能找（`discovery`），見 `docs/hardware.md`「找輸入裝置」。
//! 找不到或讀不到的裝置略過。觸控裝置讀到一半失敗時重新找、重新開（`touch_loop`）。

use std::fs::{self, File};
use std::io::Read;
use std::mem;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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
/// 筆抬起、等著看會不會接回時，觸控執行緒多久醒來一次（毫秒）；其他時候一直等到有輸入
const WAKE_MILLISECONDS: i32 = 100;
/// 觸控裝置讀取失敗後隔多久重開；一直開不起來就加倍，到 `REOPEN_MAX` 為止
const REOPEN_FIRST: Duration = Duration::from_millis(200);
const REOPEN_MAX: Duration = Duration::from_secs(5);

/// 開好的輸入裝置
type Opened = File;

fn first_existing(paths: &[&str]) -> Option<Opened> {
    let path = paths.iter().find(|path| Path::new(path).exists())?;
    File::open(path).ok()
}

fn open(device: &Device) -> Option<Opened> {
    let path = device.path();
    File::open(&path).ok()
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

/// 讀一個觸控裝置直到讀取失敗（回傳 true）或收的那端關了（false）
fn read_touch(mut file: File, sender: &Sender<Input>, rotation: &AtomicU8, portrait: (i32, i32)) -> bool {
    // 面板的 X 對到直式的高、Y 對到直式的寬（見 docs/hardware.md「觸控與手寫筆」）
    let (x, y) = (maximum(&file, ABS_MT_POSITION_X), maximum(&file, ABS_MT_POSITION_Y));
    let scale = (scale(x, portrait.1), scale(y, portrait.0));
    let mut touches = Touches::default();
    let mut output = Vec::new();
    loop {
        // 沒有等著定案的筆時一直等（-1），不定時醒來：閒著時這條執行緒不耗電
        let wait = if touches.waiting() { WAKE_MILLISECONDS } else { -1 };
        if wait_readable(&file, wait) {
            let Some(event) = read_event(&mut file) else { return true };
            touches.feed(event, transform(rotation.load(Ordering::Relaxed), portrait, scale), &mut output);
        } else {
            touches.flush(now(), &mut output);
        }
        for input in mem::take(&mut output) {
            if sender.send(input).is_err() {
                return false;
            }
        }
    }
}

/// 觸控（手指與筆）的執行緒。裝置讀取失敗時（例如休眠醒來後驅動重新註冊了裝置）重新找、重新開：
/// 執行緒一結束，觸控與筆就再也沒反應，只剩按鍵能用
fn touch_loop(mut file: File, sender: &Sender<Input>, rotation: &AtomicU8, portrait: (i32, i32)) {
    while read_touch(file, sender, rotation, portrait) {
        let mut pause = REOPEN_FIRST;
        file = loop {
            thread::sleep(pause);
            if let Some(reopened) = find_devices().0 {
                break reopened;
            }
            pause = (pause * 2).min(REOPEN_MAX);
        };
    }
}

/// 開始讀所有輸入裝置；`rotation` 是驅動的旋轉值（主執行緒轉向時更新），`portrait` 是直式寬高
pub fn spawn(sender: &Sender<Input>, rotation: &Arc<AtomicU8>, portrait: (i32, i32)) {
    let (touch, keys) = find_devices();
    if let Some(file) = touch {
        let (sender, rotation) = (sender.clone(), Arc::clone(rotation));
        thread::spawn(move || touch_loop(file, &sender, &rotation, portrait));
    }
    for mut file in keys {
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
