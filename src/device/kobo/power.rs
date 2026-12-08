//! 前光、電池、時鐘與休眠：都是 sysfs 檔案或 C 函式庫，見 `docs/hardware.md`。

use std::process::Command;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{fs, mem, ptr};

use crate::app::Status;
use crate::base::log::warn;
use crate::data::settings::Light;

const BRIGHTNESS: &str = "/sys/class/backlight/mxc_msp430.0/brightness";
const WARMTH: &str = "/sys/class/leds/aw99703-bl_FL1/color";
const CAPACITY: &str = "/sys/class/power_supply/bd71827_bat/capacity";
const BATTERY_STATUS: &str = "/sys/class/power_supply/bd71827_bat/status";
const STATE_EXTENDED: &str = "/sys/power/state-extended";
const STATE: &str = "/sys/power/state";

fn write(path: &str, value: &str) {
    if let Err(error) = fs::write(path, value) {
        warn(&format!("寫不了 {path}：{error}"));
    }
}

pub fn set_light(light: Light) {
    write(BRIGHTNESS, &if light.on { light.brightness.min(100) } else { 0 }.to_string());
    write(WARMTH, &light.warmth.min(10).to_string());
}

#[must_use]
pub fn unix_time() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |duration| duration.as_secs())
}

/// 當地時間的時、分（時區照 C 函式庫的設定：TZ 或 /etc/localtime）
#[expect(unsafe_code, reason = "localtime_r 是 C 介面")]
fn clock() -> Option<(u8, u8)> {
    // SAFETY: 傳空指標，只用回傳值
    let now = unsafe { libc::time(ptr::null_mut()) };
    // SAFETY: tm 是純資料結構，全 0 是合法值
    let mut local: libc::tm = unsafe { mem::zeroed() };
    // SAFETY: 兩個指標都指向活著的變數
    let result = unsafe { libc::localtime_r(&raw const now, &raw mut local) };
    if result.is_null() {
        return None;
    }
    Some((u8::try_from(local.tm_hour).ok()?, u8::try_from(local.tm_min).ok()?))
}

#[must_use]
pub fn status() -> Status {
    let battery = fs::read_to_string(CAPACITY).ok().and_then(|text| text.trim().parse().ok());
    let charging = fs::read_to_string(BATTERY_STATUS).is_ok_and(|text| text.trim() == "Charging");
    Status { battery, charging, clock: clock() }
}

/// 休眠，喚醒後返回；前光先關、醒來後照原設定打開
pub fn suspend(light: Light) {
    set_light(Light { on: false, ..light });
    write(STATE_EXTENDED, "1");
    thread::sleep(Duration::from_secs(2));
    if let Err(error) = Command::new("sync").status() {
        warn(&format!("sync 失敗：{error}"));
    }
    write(STATE, "mem");
    write(STATE_EXTENDED, "0");
    set_light(light);
}
