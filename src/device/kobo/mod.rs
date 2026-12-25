//! Kobo Sage 的平台：螢幕、輸入、前光、電池、時鐘、休眠、USB 線。只在 Linux 上編譯。

pub mod display;
pub mod input;
pub mod power;

use std::mem;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use display::Display;

use crate::app::{Platform, Refresh, Standby, Status, Woke};
use crate::base::geometry::Rect;
use crate::base::numeric::signed;
use crate::data::settings::Light;
use crate::device::wake;
use crate::input::{Input, Seconds};
use crate::render::graphics::Canvas;

/// 醒來後這段時間內的輸入丟掉（喚醒用的電源鍵不要再讓它睡回去），也在這段時間內判斷是不是使用者叫醒的
const WAKE_QUIET: Duration = Duration::from_millis(1500);
/// 叫醒用的電源鍵還按著時，最多再等多久放開
const WAKE_RELEASE: Duration = Duration::from_secs(5);
/// 筆在寫時一批最多等多久（一批只送一次螢幕更新）
const PEN_BATCH: Duration = Duration::from_millis(12);
/// 一批最多幾個輸入
const BATCH_LIMIT: usize = 256;
/// 淺睡前先聽這麼久的輸入：讀取執行緒把剛到的事件送過來、驅動也準備好
const STANDBY_SETTLE: Duration = Duration::from_millis(100);
/// 離鬧鐘不到這麼多秒就不淺睡
const STANDBY_MIN: u64 = 2;
/// 寫入休眠前先等驅動準備好
const SETTLE: Duration = Duration::from_secs(2);
/// 核心拒絕休眠時，隔多久再試
const RETRY: Duration = Duration::from_secs(1);
/// 連續這麼多次沒人叫醒（或核心拒絕）就不再睡回去，留在畫面上
const ATTEMPTS: u32 = 10;

#[derive(Debug)]
pub struct Kobo {
    display: Display,
    /// 驅動的旋轉值（直式是 1），輸入執行緒共用
    rotation: Arc<AtomicU8>,
    light: Light,
    inputs: Receiver<Input>,
    /// 淺睡前收到、還沒交給事件迴圈的輸入
    pending: Option<Input>,
    /// 驅動的手寫模式開著
    handwriting: bool,
    /// 第二個核心是進入手寫模式時打開的（結束時關回去）
    opened_core: bool,
    /// 啟動時的 CPU governor，手寫模式時切回去；`None` 是沒有 `powersave` 可用。離開 Zen 後由 `zen.sh` 還原
    governor: Option<String>,
}

/// 秒數的整數部分（負的、不是數字的當成 0）
fn whole_seconds(seconds: Seconds) -> u64 {
    Duration::try_from_secs_f64(seconds).map_or(0, |duration| duration.as_secs())
}

/// 設定的方向（0 直式，順時針）換成驅動的旋轉值
const fn driver_rotation(rotation: u8) -> u8 {
    (rotation + 1) % 4
}

impl Kobo {
    /// # Errors
    /// 開不了螢幕時回傳原因
    pub fn open() -> Result<Self, String> {
        let display = Display::open()?;
        let rotation = Arc::new(AtomicU8::new(driver_rotation(0)));
        let (sender, inputs) = mpsc::channel();
        input::spawn(&sender, &rotation, (signed(display.width), signed(display.height)));
        // 平常只用一個核心，手寫模式才打開第二個（`set_handwriting`）
        power::offline_other_cores();
        let governor = power::governor_before_powersave();
        if governor.is_some() {
            power::set_governor(power::POWERSAVE);
        }
        Ok(Self {
            display,
            rotation,
            light: Light::default(),
            inputs,
            pending: None,
            handwriting: false,
            opened_core: false,
            governor,
        })
    }

    /// 醒來後一小段時間內的輸入都丟掉，回傳其中有沒有使用者叫醒的動作；叫醒的電源鍵還按著就等它放開
    fn woken_by_user(&self) -> bool {
        let woke = Instant::now();
        let (mut by_user, mut holding) = (false, false);
        loop {
            let limit = if holding { WAKE_RELEASE } else { WAKE_QUIET };
            let Some(left) = limit.checked_sub(woke.elapsed()) else { return by_user };
            let Some(input) = self.inputs.recv_timeout(left).ok() else { return by_user };
            by_user |= wake::by_user(&input);
            holding = wake::holds_power(&input, holding);
        }
    }

    /// 等下一個輸入（最多 `timeout`），再收齊已經排隊的；筆在寫時多等 `PEN_BATCH` 湊成一批，一批只送一次螢幕更新
    #[must_use]
    pub fn next_batch(&mut self, timeout: Duration) -> Vec<Input> {
        let Some(first) = self.next(timeout) else { return Vec::new() };
        let started = Instant::now();
        let mut pen = matches!(first, Input::Pen { .. });
        let mut batch = vec![first];
        while batch.len() < BATCH_LIMIT {
            let input = if pen {
                let Some(left) = PEN_BATCH.checked_sub(started.elapsed()) else { break };
                self.next(left)
            } else {
                self.inputs.try_recv().ok()
            };
            let Some(input) = input else { break };
            pen |= matches!(input, Input::Pen { .. });
            batch.push(input);
        }
        batch
    }

    /// 等下一個輸入，最多 `timeout`
    #[must_use]
    pub fn next(&mut self, timeout: Duration) -> Option<Input> {
        self.pending.take().or_else(|| self.inputs.recv_timeout(timeout).ok())
    }
}

impl Platform for Kobo {
    fn size(&self) -> (usize, usize) {
        if self.rotation.load(Ordering::Relaxed) % 2 == 1 {
            (self.display.width, self.display.height)
        } else {
            (self.display.height, self.display.width)
        }
    }

    /// 手寫模式開著時只送黑白快速更新；灰階更新（例如抬筆後把筆跡重畫成灰階）先關手寫模式、送出、再打開，
    /// 而且不等它畫完，免得卡住下一筆。手寫模式裡夾著別的更新會讓驅動卡死、被看門狗重開機（docs/hardware.md）
    fn present(&mut self, canvas: &Canvas, rect: Rect, refresh: Refresh) {
        let rotation = self.rotation.load(Ordering::Relaxed);
        if self.handwriting && refresh != Refresh::Fast {
            self.display.set_handwriting(false);
            self.display.present(canvas, rect, refresh, rotation, false);
            self.display.set_handwriting(true);
        } else {
            self.display.present(canvas, rect, refresh, rotation, !self.handwriting);
        }
    }

    fn set_handwriting(&mut self, on: bool) {
        if on == self.handwriting {
            return;
        }
        if on {
            // 手寫模式的驅動很吃處理器，不能鎖在最低頻率
            if let Some(governor) = &self.governor {
                power::set_governor(governor);
            }
            self.opened_core = power::online_second_core();
        }
        self.display.set_handwriting(on);
        self.handwriting = on;
        // 驅動在手寫模式關掉後才不需要第二個核心
        if !on && mem::take(&mut self.opened_core) {
            power::offline_second_core();
        }
        if !on && self.governor.is_some() {
            power::set_governor(power::POWERSAVE);
        }
    }

    fn rotate(&mut self, rotation: u8) {
        self.rotation.store(driver_rotation(rotation % 4), Ordering::Relaxed);
    }

    fn set_light(&mut self, light: Light) {
        self.light = light;
        power::set_light(light);
    }

    fn status(&self) -> Status {
        power::status()
    }

    fn unix_time(&self) -> u64 {
        power::unix_time()
    }

    /// 輸入事件的時間是 `CLOCK_REALTIME`，這裡用同一個時鐘
    fn now(&self) -> Seconds {
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |duration| duration.as_secs_f64())
    }

    /// 睡的時間用真實時間（`now`）算：`Instant` 是 `CLOCK_MONOTONIC`，休眠時不走。
    /// 有時限時用 RTC 的鬧鐘叫醒（`power::set_wake_alarm`），醒來發現過了時限就回傳 `Woke::Timeout`
    fn suspend(&mut self, limit: Option<Seconds>) -> Woke {
        self.set_handwriting(false);
        self.pending = None;
        while self.inputs.try_recv().is_ok() {}
        power::prepare_suspend(self.light);
        thread::sleep(SETTLE);
        let fell_asleep = self.now();
        let deadline = limit.map(|limit| fell_asleep + limit);
        let mut woke = Woke::Restless;
        for _attempt in 1..=ATTEMPTS {
            if let Some(deadline) = deadline {
                let left = deadline - self.now();
                if left <= 0.0 {
                    woke = Woke::Timeout;
                    break;
                }
                power::set_wake_alarm(Some(whole_seconds(left)));
            }
            if power::enter_suspend().is_err() {
                // 剛按過電源鍵時常被拒絕一次，隔一秒再試
                thread::sleep(RETRY);
                continue;
            }
            if self.woken_by_user() {
                woke = Woke::User;
                break;
            }
        }
        if woke == Woke::Restless && deadline.is_some_and(|deadline| self.now() >= deadline) {
            woke = Woke::Timeout;
        }
        if deadline.is_some() {
            power::set_wake_alarm(None);
        }
        // 要關機時不開前光
        power::finish_suspend(if woke == Woke::Timeout { Light { on: false, ..self.light } } else { self.light });
        woke
    }

    fn standby(&mut self, limit: Option<Seconds>) -> Standby {
        if !power::standby_supported() {
            return Standby::Unsupported;
        }
        // 部分機型接著電源時淺睡會弄壞核心的電源管理；接著電源也不缺電
        if power::plugged_in() {
            return Standby::Refused;
        }
        let seconds = limit.map(whole_seconds);
        if seconds.is_some_and(|seconds| seconds < STANDBY_MIN) {
            return Standby::Skipped;
        }
        if seconds.is_some_and(|seconds| power::arm_wake_alarm(seconds).is_err()) {
            return Standby::Refused;
        }
        // 聽完緊接著就睡，中間漏掉輸入的空檔最小
        if self.pending.is_none() {
            self.pending = self.inputs.recv_timeout(STANDBY_SETTLE).ok();
        }
        let result = if self.pending.is_some() {
            Standby::Skipped
        } else if power::enter_standby().is_ok() {
            Standby::Slept
        } else {
            Standby::Refused
        };
        if seconds.is_some() {
            power::set_wake_alarm(None);
        }
        result
    }
}
