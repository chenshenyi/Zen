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
    /// 休眠，喚醒後才返回
    fn suspend(&mut self);
    /// 手寫模式：螢幕驅動改用手寫的快速更新（只對黑白快速模式有效）
    fn set_handwriting(&mut self, _on: bool) {}
}
