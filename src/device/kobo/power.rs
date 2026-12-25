//! 前光、電池、時鐘與休眠：都是 sysfs 檔案或 C 函式庫，見 `docs/hardware.md`。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{fs, io, mem, ptr};

use crate::app::Status;
use crate::data::settings::Light;

const BRIGHTNESS: &str = "/sys/class/backlight/mxc_msp430.0/brightness";
const WARMTH: &str = "/sys/class/leds/aw99703-bl_FL1/color";
const POWER_SUPPLY: &str = "/sys/class/power_supply";
const STATE_EXTENDED: &str = "/sys/power/state-extended";
const STATE: &str = "/sys/power/state";
const CPUS: &str = "/sys/devices/system/cpu";
const SECOND_CORE: &str = "/sys/devices/system/cpu/cpu1/online";
const GOVERNOR: &str = "/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor";
const AVAILABLE_GOVERNORS: &str = "/sys/devices/system/cpu/cpu0/cpufreq/scaling_available_governors";
/// 固定在最低頻率的 governor
pub const POWERSAVE: &str = "powersave";
/// RTC 的鬧鐘：寫「+秒數」設定、寫 0 取消；響了會把機器從休眠叫醒
const WAKE_ALARM: &str = "/sys/class/rtc/rtc0/wakealarm";

fn write(path: &str, value: &str) {
    // 驅動與 sysfs 寫不了時不讓程式停下來，也不留記錄
    let _ignored: io::Result<()> = fs::write(path, value);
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

/// 電池的 sysfs 資料夾：`/sys/class/power_supply/` 底下 `type` 是 `Battery`、有 `capacity` 的那個（第一次用時找、記下來）
fn battery() -> Option<&'static Path> {
    static BATTERY: OnceLock<Option<PathBuf>> = OnceLock::new();
    BATTERY
        .get_or_init(|| {
            let mut folders: Vec<PathBuf> = fs::read_dir(POWER_SUPPLY)
                .map_or_default(|entries| entries.filter_map(|entry| entry.ok().map(|entry| entry.path())).collect());
            folders.sort();
            let has_capacity = |folder: &&PathBuf| folder.join("capacity").exists();
            let is_battery =
                |folder: &&PathBuf| fs::read_to_string(folder.join("type")).is_ok_and(|kind| kind.trim() == "Battery");
            // 先找類型是 Battery 的，沒有就用第一個有電量的
            folders
                .iter()
                .find(|folder| is_battery(folder) && has_capacity(folder))
                .or_else(|| folders.iter().find(has_capacity))
                .cloned()
        })
        .as_deref()
}

#[must_use]
pub fn status() -> Status {
    let read = |name: &str| battery().and_then(|folder| fs::read_to_string(folder.join(name)).ok());
    let battery = read("capacity").and_then(|text| text.trim().parse().ok());
    let charging = read("status").is_some_and(|text| text.trim() == "Charging");
    Status { battery, charging, clock: clock() }
}

/// 準備休眠：關前光、告訴驅動要進入休眠、把檔案寫回儲存空間
pub fn prepare_suspend(light: Light) {
    set_light(Light { on: false, ..light });
    write(STATE_EXTENDED, "1");
}

/// 進入休眠，醒來後才返回；核心拒絕（例如剛好有喚醒事件）時回傳錯誤
///
/// # Errors
/// 寫 `/sys/power/state` 失敗
pub fn enter_suspend() -> io::Result<()> {
    let _ignored: io::Result<_> = Command::new("sync").status();
    fs::write(STATE, "mem")
}

/// 設定 `seconds` 秒後把機器從休眠叫醒（先取消舊的：已經設了鬧鐘時核心不收新的）；`None` 只取消
pub fn set_wake_alarm(seconds: Option<u64>) {
    write(WAKE_ALARM, "0");
    if let Some(seconds) = seconds {
        write(WAKE_ALARM, &alarm_after(seconds));
    }
}

/// 同 `set_wake_alarm`，但回報有沒有設成：淺睡前鬧鐘沒設好就不能睡
///
/// # Errors
/// 寫 `wakealarm` 失敗
pub fn arm_wake_alarm(seconds: u64) -> io::Result<()> {
    write(WAKE_ALARM, "0");
    fs::write(WAKE_ALARM, alarm_after(seconds))
}

fn alarm_after(seconds: u64) -> String {
    format!("+{}", seconds.max(1))
}

/// 核心有沒有淺睡
#[must_use]
pub fn standby_supported() -> bool {
    fs::read_to_string(STATE).is_ok_and(|states| states.split_whitespace().any(|state| state == "standby"))
}

/// 接著電源（充電器或電腦）：`type` 是 `USB` 的電源 `online` 不是 0（跟 `zen.sh` 看的一樣），或電池在充電、已充滿
#[must_use]
pub fn plugged_in() -> bool {
    let read = |path: PathBuf| fs::read_to_string(path).map(|text| text.trim().to_owned()).ok();
    let charging = battery()
        .and_then(|folder| read(folder.join("status")))
        .is_some_and(|status| status == "Charging" || status == "Full");
    charging
        || fs::read_dir(POWER_SUPPLY).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                let folder = entry.path();
                read(folder.join("type")).is_some_and(|kind| kind == "USB")
                    && read(folder.join("online")).is_some_and(|online| online != "0")
            })
        })
}

/// 淺睡，醒來後才返回。不寫 `state-extended`：寫了觸控面板跟著睡、碰螢幕叫不醒
///
/// # Errors
/// 核心拒絕（例如螢幕還在更新、有沒讀完的輸入）
pub fn enter_standby() -> io::Result<()> {
    fs::write(STATE, "standby")
}

/// 醒來之後：告訴驅動休眠結束、前光照原設定打開
pub fn finish_suspend(light: Light) {
    write(STATE_EXTENDED, "0");
    set_light(light);
}

/// 核心有 `powersave` 時回傳目前的 governor（要切回去用的）；沒有或讀不到時 `None`，不去動它
#[must_use]
pub fn governor_before_powersave() -> Option<String> {
    let available = fs::read_to_string(AVAILABLE_GOVERNORS).ok()?;
    available.split_whitespace().any(|name| name == POWERSAVE).then_some(())?;
    fs::read_to_string(GOVERNOR).ok().map(|name| name.trim().to_owned())
}

pub fn set_governor(name: &str) {
    write(GOVERNOR, name);
}

/// 只留第一個核心：其他核心（`cpu1` 以後有 `online` 的）在線上的都關掉。啟動時呼叫；回到 Kobo 原本的系統後由 Nickel 自己管核心
pub fn offline_other_cores() {
    let Ok(entries) = fs::read_dir(CPUS) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let secondary = name
            .to_str()
            .and_then(|name| name.strip_prefix("cpu"))
            .and_then(|number| number.parse::<u32>().ok())
            .is_some_and(|number| number > 0);
        let online = entry.path().join("online");
        if secondary && fs::read_to_string(&online).is_ok_and(|value| value.trim() == "1") {
            let _ignored: io::Result<()> = fs::write(&online, b"0");
        }
    }
}

/// 手寫模式時驅動的影像處理執行緒會佔滿一個核心，至少要兩個核心在線上才不會拖慢輸入（docs/hardware.md「手寫模式」）。
/// 只有這時打開第二個核心，回傳有沒有打開（結束手寫模式時用 `offline_second_core` 關回去）
#[must_use]
pub fn online_second_core() -> bool {
    fs::read_to_string(SECOND_CORE).is_ok_and(|value| value.trim() == "0") && fs::write(SECOND_CORE, b"1").is_ok()
}

/// 把 `online_second_core` 打開的第二個核心關回去
pub fn offline_second_core() {
    let _ignored: io::Result<()> = fs::write(SECOND_CORE, b"0");
}
