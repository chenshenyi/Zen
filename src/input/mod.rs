//! 輸入事件：裝置驅動（或模擬器）送進來的原始事件，與從觸控組出來的手勢。

pub mod gesture;

use crate::base::geometry::Point;

/// 秒（單調遞增的時間，只用來算間隔）
pub type Seconds = f64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Down,
    Move,
    Up,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Button {
    /// 往後翻（下一頁）
    Forward,
    /// 往前翻（上一頁）
    Backward,
    Power,
    /// 皮套闔上（按下）或打開（放開）
    Cover,
    /// 筆身的橡皮擦鍵
    Eraser,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Input {
    /// 手指（螢幕座標）
    Touch {
        id: i32,
        phase: Phase,
        point: Point,
        time: Seconds,
    },
    /// 手寫筆；壓力 0～1
    Pen {
        phase: Phase,
        point: Point,
        pressure: f32,
        time: Seconds,
    },
    Button {
        button: Button,
        pressed: bool,
        time: Seconds,
    },
    /// 重力感應判斷出的方向（0～3，順時針，0 是直式）
    Orientation(u8),
    /// 接電腦的 USB 線接上（true）或拔掉
    Usb(bool),
}

impl Input {
    /// 事件發生的時間；方向改變、USB 線沒有時間
    #[must_use]
    pub const fn time(&self) -> Option<Seconds> {
        match *self {
            Self::Touch { time, .. } | Self::Pen { time, .. } | Self::Button { time, .. } => Some(time),
            Self::Orientation(_) | Self::Usb(_) => None,
        }
    }
}
