//! 停手幾秒就淺睡（`standby-after`）：電子紙停著不耗電，讓晶片在兩次翻頁之間也睡。
//! 跟休眠不同：不換畫面、不關燈，一碰就醒、那一下照常處理。關前光、休眠、關機的時間照舊，用鬧鐘叫醒。

use super::super::{App, Platform, Standby};
use crate::input::Seconds;

/// 醒來後（沒有輸入）至少醒著這麼久才再睡：等叫醒它的輸入送到
const AWAKE: Seconds = 2.0;
/// 一直睡不了時，重試的間隔加倍到這麼長為止
const RETRY_MAX: Seconds = 60.0;
/// 背景還在畫頁時，隔多久再看
const BUSY_RETRY: Seconds = 1.0;

/// 下一次淺睡的時機；有輸入就回到預設值
#[derive(Debug, Clone, Copy, Default)]
pub struct Dozing {
    /// 這個時間（`Platform::now`）以前不睡
    not_before: Option<Seconds>,
    /// 上一次睡不了之後等了多久（0 是上一次睡得了）
    retry: Seconds,
    unsupported: bool,
}

impl Dozing {
    /// 有輸入了：從這次輸入重新算（沒有淺睡的機器照樣記著）
    pub const fn reset(&mut self) {
        self.not_before = None;
        self.retry = 0.0;
    }
}

#[expect(clippy::multiple_inherent_impl, reason = "淺睡放在這裡，power/mod.rs 只管休眠與前光")]
impl<P: Platform> App<P> {
    /// 到可以淺睡還有幾秒（不淺睡時是無限大）
    pub(super) fn standby_wait(&self, now: Seconds) -> Seconds {
        let after = self.context.settings.standby_after;
        // 手寫模式的螢幕驅動要一直跑；電源鍵按著時在等它放開
        if after == 0 || self.dozing.unsupported || self.context.handwriting || self.power_since.is_some() {
            return Seconds::INFINITY;
        }
        let due = self.last_input + Seconds::from(after);
        self.dozing.not_before.map_or(due, |floor| due.max(floor)) - now
    }

    /// 停手夠久就淺睡，醒來才返回
    pub(super) fn doze(&mut self) {
        let now = self.platform.now();
        if self.standby_wait(now) > 0.0 {
            return;
        }
        // 背景還在畫頁：睡了會停在一半
        if self.stack.iter_mut().any(|screen| screen.busy()) {
            self.dozing.not_before = Some(now + BUSY_RETRY);
            return;
        }
        let limit = Some(self.stage_wait(now)).filter(|wait| wait.is_finite());
        let result = self.platform.standby(limit);
        let delay = match result {
            Standby::Slept | Standby::Skipped => {
                self.dozing.retry = 0.0;
                AWAKE
            }
            Standby::Refused => {
                self.dozing.retry = (self.dozing.retry * 2.0).clamp(AWAKE, RETRY_MAX);
                self.dozing.retry
            }
            Standby::Unsupported => {
                self.dozing.unsupported = true;
                return;
            }
        };
        self.activity.standby(result);
        self.dozing.not_before = Some(self.platform.now() + delay);
    }
}
