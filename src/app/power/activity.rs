//! 醒著的時候做了多少事：定時醒來幾次、處理幾批輸入、重畫幾次、送了幾次螢幕更新（各種方式、面積）、
//! 閒下來預先準備幾次。電子紙更新與 CPU 醒來是主要的耗電；模擬器的 `idle` 指令用它看哪個行為最多
//! （`docs/development.md`「耗電」）。只計數。

use crate::app::{Refresh, Standby};
use crate::base::geometry::Rect;
use crate::input::Seconds;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Activity {
    /// 從什麼時候開始算
    pub since: Seconds,
    /// 沒有輸入、定時醒來（`App::tick`）
    pub ticks: u32,
    /// 輸入：幾批、幾個
    pub batches: u32,
    pub inputs: u32,
    pub redraws: u32,
    /// 送到螢幕的次數：快速、一般、全畫面重刷
    pub fast: u32,
    pub partial: u32,
    pub full: u32,
    /// 送到螢幕的像素總數
    pub pixels: u64,
    /// 螢幕更新後讓畫面預先準備（`Screen::idle`：PDF 背景畫頁、EPUB 排下一章）
    pub prepares: u32,
    /// 淺睡成功、睡不了的次數
    pub dozes: u32,
    pub refused: u32,
}

impl Activity {
    #[must_use]
    pub fn new(since: Seconds) -> Self {
        Self { since, ..Self::default() }
    }

    pub const fn standby(&mut self, result: Standby) {
        match result {
            Standby::Slept => self.dozes += 1,
            Standby::Refused => self.refused += 1,
            Standby::Skipped | Standby::Unsupported => {}
        }
    }

    pub fn present(&mut self, rect: Rect, refresh: Refresh) {
        let count = match refresh {
            Refresh::Fast => &mut self.fast,
            Refresh::Partial => &mut self.partial,
            Refresh::Full => &mut self.full,
        };
        *count += 1;
        let area = i64::from(rect.width().max(0)) * i64::from(rect.height().max(0));
        self.pixels += u64::try_from(area).unwrap_or(0);
    }

    /// 一行記錄：`why` 是為什麼現在寫（休眠、離開、滿一小時）
    #[must_use]
    pub fn report(&self, now: Seconds, why: &str) -> String {
        let seconds = (now - self.since).max(0.0);
        let screens = self.fast + self.partial + self.full;
        let ten_thousands = self.pixels.div_euclid(10_000);
        format!(
            "活動（{why}）：醒著 {seconds:.0} 秒；定時醒來 {} 次；輸入 {} 批（{} 個）；重畫 {} 次；\
             送螢幕 {screens} 次（快速 {}、一般 {}、全刷 {}；共 {ten_thousands} 萬像素）；預先準備 {} 次；\
             淺睡 {} 次（睡不了 {} 次）",
            self.ticks,
            self.batches,
            self.inputs,
            self.redraws,
            self.fast,
            self.partial,
            self.full,
            self.prepares,
            self.dozes,
            self.refused
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presents_are_counted_by_kind_and_area() {
        let mut activity = Activity::new(100.0);
        activity.present(Rect::sized(0, 0, 1440, 1920), Refresh::Full);
        activity.present(Rect::sized(0, 0, 1000, 1000), Refresh::Partial);
        activity.present(Rect::sized(0, 0, 10, 10), Refresh::Fast);
        activity.ticks = 3;
        assert_eq!((activity.fast, activity.partial, activity.full), (1, 1, 1));
        assert_eq!(activity.pixels, 1440 * 1920 + 1_000_000 + 100);
        let line = activity.report(160.0, "休眠");
        assert!(line.contains("醒著 60 秒"), "{line}");
        assert!(line.contains("定時醒來 3 次"), "{line}");
        assert!(line.contains("送螢幕 3 次（快速 1、一般 1、全刷 1；共 376 萬像素）"), "{line}");
    }
}
