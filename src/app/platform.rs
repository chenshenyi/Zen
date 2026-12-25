//! 硬體：螢幕、前光、電池、時鐘。裝置（`device`）與模擬器（`sim`）各實作一份。

use super::Refresh;
use crate::base::geometry::Rect;
use crate::data::settings::Light;
use crate::input::Seconds;
use crate::render::graphics::Canvas;

/// 狀態列的資料
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Status {
    /// 電量（0～100）
    pub battery: Option<u8>,
    pub charging: bool,
    /// 當地時間（時、分）
    pub clock: Option<(u8, u8)>,
}

/// 休眠怎麼結束的
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Woke {
    /// 使用者叫醒（按鍵、碰螢幕、打開皮套、接上電腦）
    User,
    /// 一直自己醒來、沒人叫醒，不再睡回去，留在畫面上（App 沒操作一段時間後會再睡）
    Restless,
    /// 睡到時限都沒人叫醒
    Timeout,
}

/// 淺睡（`Platform::standby`）的結果
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standby {
    /// 睡過、醒來了（使用者的輸入、鬧鐘或其他喚醒事件；輸入照常由事件迴圈收到）
    Slept,
    /// 這次沒睡：剛好有輸入進來，或離鬧鐘太近不值得睡
    Skipped,
    /// 現在睡不了（接著電源、鬧鐘設不了、核心拒絕）：隔久一點再試
    Refused,
    /// 這台機器沒有淺睡
    Unsupported,
}

pub trait Platform {
    /// 目前方向下的畫面寬高
    fn size(&self) -> (usize, usize);
    /// 把畫布的 `rect` 送到螢幕
    fn present(&mut self, canvas: &Canvas, rect: Rect, refresh: Refresh);
    /// 螢幕方向：0 直式，1～3 順時針轉 90 度的倍數
    fn rotate(&mut self, rotation: u8);
    fn set_light(&mut self, light: Light);
    fn status(&self) -> Status;
    /// 現在的 Unix 時間（秒）
    fn unix_time(&self) -> u64;
    /// 現在的時間，跟輸入事件的 `time` 同一個時鐘（用來判斷哪些輸入是忙的時候進來的）
    fn now(&self) -> Seconds;
    /// 休眠，喚醒後才返回；`limit` 秒（真實時間）還沒人叫醒就醒來、回傳 `Woke::Timeout`
    fn suspend(&mut self, limit: Option<Seconds>) -> Woke;
    /// 淺睡：畫面與前光不動、輸入裝置醒著，任何輸入都叫得醒。`limit` 秒後用鬧鐘叫醒。
    /// 叫醒的那個輸入不丟掉
    fn standby(&mut self, _limit: Option<Seconds>) -> Standby {
        Standby::Unsupported
    }
    /// 手寫模式：螢幕驅動改用手寫的快速更新（只對黑白快速模式有效）
    fn set_handwriting(&mut self, _on: bool) {}
}
