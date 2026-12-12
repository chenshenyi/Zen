//! 沒操作時分階段省電：先關前光（`light-off-after`），再休眠（`sleep-after`），睡太久沒人叫醒就關機（`power-off-after`）。
//! 開了 `standby-after` 時，停手幾秒後在這些階段之間待機（記憶體、螢幕、前光照舊，一有輸入或到下一個階段就醒來）。
//! 關前光只動燈，不改設定；一有輸入或醒來就照設定開回來。醒著時做了多少事在 `activity`（模擬器量耗電用）。

pub mod activity;

use std::mem;

use activity::Activity;

use super::{App, Outcome, Platform, Refresh, Woke};
use crate::data::settings::Light;
use crate::input::Seconds;

const SECONDS_PER_HOUR: Seconds = 3600.0;

#[expect(clippy::multiple_inherent_impl, reason = "沒操作時的省電放在這裡，mod.rs 才不會超過 400 行")]
impl<P: Platform> App<P> {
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
        let idle = now - self.last_input;
        [self.dim_after(), self.sleep_after()]
            .into_iter()
            .flatten()
            .map(|after| after - idle)
            .fold(f64::INFINITY, f64::min)
    }

    /// 到該待機還有幾秒；沒開待機、手寫中（驅動在手寫模式）或核心拒絕過時是無限大
    pub(super) fn standby_wait(&self, now: Seconds) -> Seconds {
        let seconds = self.context.settings.standby_after;
        if seconds == 0 || self.context.handwriting || self.standby_refused {
            return f64::INFINITY;
        }
        self.last_input + f64::from(seconds) - now
    }

    /// 沒操作夠久就關前光或休眠；兩者之間該待機就待機，睡到下一個階段（沒有就一直睡到有輸入）
    pub(super) fn idle_step(&mut self) {
        let now = self.platform.now();
        let idle = now - self.last_input;
        if self.sleep_after().is_some_and(|after| idle >= after) {
            self.suspend();
            return;
        }
        if self.dim_after().is_some_and(|after| idle >= after) {
            self.dimmed = true;
            self.platform.set_light(Light { on: false, ..self.context.settings.light });
        }
        if self.standby_wait(now) <= 0.0 {
            self.persist();
            let wake_in = Some(self.idle_wait(now)).filter(|seconds| seconds.is_finite());
            self.activity.standbys += 1;
            self.standby_refused = !self.platform.standby(wake_in);
        }
    }

    /// 醒著時做了多少事（從上一次休眠、離開或 `restart_activity` 起算）
    #[must_use]
    pub const fn activity(&self) -> &Activity {
        &self.activity
    }

    /// 上一段活動（休眠或離開前那段）
    #[must_use]
    pub const fn previous_activity(&self) -> &Activity {
        &self.previous_activity
    }

    /// 從現在開始重新算活動
    pub fn restart_activity(&mut self) {
        self.activity = Activity::new(self.platform.now());
    }

    /// 這段活動結束（休眠、離開）：留成 `previous_activity`，重新開始算
    pub(super) fn end_activity(&mut self) {
        self.previous_activity = mem::replace(&mut self.activity, Activity::new(self.platform.now()));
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
        self.end_activity();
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
