//! 讀輸入裝置：每個裝置一條執行緒，解碼後送進同一個通道。觸控那條每 0.1 秒醒一次，
//! 把沒接回的筆「抬起」送出。裝置路徑見 `docs/hardware.md`「觸控與手寫筆」「按鍵」。

use std::fs::File;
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
use crate::device::events::{EVENT_SIZE, RawEvent, Touches, Transform, key, parse};
use crate::input::Input;

const TOUCH: [&str; 2] = ["/dev/input/by-path/platform-2-0010-event", "/dev/input/event1"];
const BUTTONS: [&str; 2] = ["/dev/input/by-path/platform-gpio-keys-event", "/dev/input/event0"];
const POWER: [&str; 3] = [
    "/dev/input/by-path/platform-bd71828-pwrkey.6.auto-event",
    "/dev/input/by-path/platform-bd71828-pwrkey.4.auto-event",
    "/dev/input/by-path/platform-bd71828-pwrkey-event",
];
/// 觸控執行緒最久等多久醒來一次（毫秒）
const WAKE_MILLISECONDS: i32 = 100;

fn first_existing(paths: &[&str]) -> Option<File> {
    paths.iter().find(|path| Path::new(path).exists()).and_then(|path| File::open(path).ok())
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |duration| duration.as_secs_f64())
}

/// 等裝置有資料，最多 `milliseconds`；回傳有沒有資料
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
const fn transform(rotation: u8, (width, height): (i32, i32)) -> Transform {
    if rotation % 2 == 1 {
        Transform { rotation, width, height }
    } else {
        Transform { rotation, width: height, height: width }
    }
}

/// 開始讀所有輸入裝置；`rotation` 是驅動的旋轉值（主執行緒轉向時更新），`portrait` 是直式寬高
pub fn spawn(sender: &Sender<Input>, rotation: &Arc<AtomicU8>, portrait: (i32, i32)) {
    if let Some(mut file) = first_existing(&TOUCH) {
        let (sender, rotation) = (sender.clone(), Arc::clone(rotation));
        thread::spawn(move || {
            let mut touches = Touches::default();
            let mut output = Vec::new();
            loop {
                if wait_readable(&file, WAKE_MILLISECONDS) {
                    let Some(event) = read_event(&mut file) else { break };
                    touches.feed(event, transform(rotation.load(Ordering::Relaxed), portrait), &mut output);
                } else {
                    touches.flush(now(), &mut output);
                }
                for input in mem::take(&mut output) {
                    if sender.send(input).is_err() {
                        return;
                    }
                }
            }
        });
    } else {
        warn("找不到觸控面板");
    }
    for paths in [&BUTTONS[..], &POWER[..]] {
        let Some(mut file) = first_existing(paths) else {
            warn(&format!("找不到按鍵裝置 {}", paths.first().copied().unwrap_or_default()));
            continue;
        };
        let (sender, rotation) = (sender.clone(), Arc::clone(rotation));
        thread::spawn(move || {
            while let Some(event) = read_event(&mut file) {
                // 驅動旋轉值 0 是其中一個橫式方向（未在實機確認）
                let flip = rotation.load(Ordering::Relaxed) == 0;
                if let Some(input) = key(event, flip)
                    && sender.send(input).is_err()
                {
                    return;
                }
            }
        });
    }
}
