//! 沒操作時分階段省電：先關前光（`light-off-after`），再休眠（`sleep-after`），睡太久沒人叫醒就關機（`power-off-after`）。
//! 關前光只動燈，不改設定；一有輸入或醒來就照設定開回來。耗電的記錄在 `activity`。

pub mod activity;

use std::mem;

use activity::{Activity, REPORT_EVERY};

use super::{App, Outcome, Platform, Refresh, Woke};
use crate::base::log::warn;
use crate::data::settings::Light;
use crate::input::Seconds;

const SECONDS_PER_HOUR: Seconds = 3600.0;

#[expect(clippy::multiple_inherent_impl, reason = "沒操作時的省電放在這裡，mod.rs 才不會超過 400 行")]
impl<P: Platform> App<P> {
    /// 問要不要連線到電腦時不關燈也不睡
    fn asking(&self) -> bool {
        self.stack.last().is_some_and(|screen| screen.closes_on_unplug())
    }

    /// 前光有開、還沒關掉時，沒操作幾秒後關前光；沒有這個階段時是 None
    fn dim_after(&self) -> Option<Seconds> {
        let minutes = self.context.settings.light_off_after;
        (minutes > 0 && self.context.settings.light.on && !self.dimmed).then(|| f64::from(minutes) * 60.0)
    }

    fn sleep_after(&self) -> Option<Seconds> {
        let minutes = self.context.settings.sleep_after;
        (minutes > 0).then(|| f64::from(minutes) * 60.0)
    }

    /// 到下一個省電階段還有幾秒（沒有就是無限大）
    pub(super) fn idle_wait(&self, now: Seconds) -> Seconds {
        if self.asking() {
            return f64::INFINITY;
        }
        let idle = now - self.last_input;
        [self.dim_after(), self.sleep_after()]
            .into_iter()
            .flatten()
            .map(|after| after - idle)
            .fold(f64::INFINITY, f64::min)
    }

    /// 沒操作夠久就關前光或休眠；休眠了回傳 true
    pub(super) fn idle_step(&mut self) -> bool {
        if self.asking() {
            return false;
        }
        let now = self.platform.now();
        if now - self.activity.since >= REPORT_EVERY {
            self.log_activity("醒著滿一小時");
        }
        let idle = now - self.last_input;
        if self.sleep_after().is_some_and(|after| idle >= after) {
            self.suspend();
            return true;
        }
        if self.dim_after().is_some_and(|after| idle >= after) {
            self.dimmed = true;
            self.platform.set_light(Light { on: false, ..self.context.settings.light });
        }
        false
    }

    /// 醒著時做了多少事（從上一次寫記錄或 `restart_activity` 起算）
    #[must_use]
    pub const fn activity(&self) -> &Activity {
        &self.activity
    }

    /// 上一次寫進記錄的活動（例如休眠前那段）
    #[must_use]
    pub const fn logged_activity(&self) -> &Activity {
        &self.logged_activity
    }

    /// 從現在開始重新算活動
    pub fn restart_activity(&mut self) {
        self.activity = Activity::new(self.platform.now());
    }

    /// 活動寫一行記錄（只在裝置上寫：模擬器與測試的輸出保持乾淨），重新開始算
    pub(super) fn log_activity(&mut self, why: &str) {
        let line = self.activity.report(self.platform.now(), why);
        self.logged_activity = mem::replace(&mut self.activity, Activity::new(self.platform.now()));
        if cfg!(target_os = "linux") {
            warn(&line);
        }
    }

    /// 再睡多久沒人叫醒就關機（秒）；不自動關機時是 None
    fn power_off_in(&self, now: Seconds) -> Option<Seconds> {
        let hours = self.context.settings.power_off_after;
        let since = self.asleep_since.unwrap_or(now);
        let total = f64::from(hours) * SECONDS_PER_HOUR;
        (hours > 0).then(|| (total - (now - since)).max(0.0))
    }

    /// 休眠：寫進改動、結束手寫模式（醒來是一般模式）、換上休眠畫面，醒來後整頁重畫。
    /// 睡到 `power-off-after` 都沒人叫醒就結束、關機（`Outcome::PowerOff`）
    pub(super) fn suspend(&mut self) {
        self.persist();
        if self.context.handwriting {
            self.context.handwriting = false;
            self.platform.set_handwriting(false);
        }
        if let Some(painter) = self.sleep_screen {
            self.paint(painter);
        }
        self.log_activity("休眠");
        let now = self.platform.now();
        let limit = self.power_off_in(now);
        self.asleep_since.get_or_insert(now);
        match self.platform.suspend(limit) {
            Woke::User => self.asleep_since = None,
            Woke::Restless => {}
            Woke::Timeout => {
                self.finish(Outcome::PowerOff);
                return;
            }
        }
        self.brighten();
        self.last_input = self.platform.now();
        self.activity = Activity::new(self.last_input);
        self.redraw(Refresh::Full);
    }

    /// 關掉的前光照設定開回來
    pub(super) fn brighten(&mut self) {
        if self.dimmed {
            self.dimmed = false;
            self.platform.set_light(self.context.settings.light);
        }
    }
}
