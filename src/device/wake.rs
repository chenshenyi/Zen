//! 休眠醒來後判斷是不是使用者叫醒的（不碰硬體，Mac 上也能測）。Kobo 偶爾會沒有按鍵就醒來，
//! 這時要再睡回去；見 `docs/hardware.md`「啟動、退出與休眠」。

use crate::input::{Button, Input, Phase};

/// 這個輸入代表使用者在叫醒機器：按下任何鍵（皮套打開）、手指或筆碰到螢幕、接上電腦（醒來問要不要連線）
#[must_use]
pub const fn by_user(input: &Input) -> bool {
    match *input {
        Input::Button { button: Button::Cover, pressed, .. } => !pressed,
        Input::Button { pressed, .. } => pressed,
        Input::Touch { phase, .. } | Input::Pen { phase, .. } => matches!(phase, Phase::Down),
        Input::Orientation(_) => false,
        Input::Usb(connected) => connected,
    }
}

/// 電源鍵按下了、還沒放開
#[must_use]
pub const fn holds_power(input: &Input, holding: bool) -> bool {
    match *input {
        Input::Button { button: Button::Power, pressed, .. } => pressed,
        Input::Touch { .. } | Input::Pen { .. } | Input::Button { .. } | Input::Orientation(_) | Input::Usb(_) => {
            holding
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::geometry::Point;

    #[test]
    fn presses_and_touches_wake_but_releases_and_tilts_do_not() {
        let button = |button, pressed| Input::Button { button, pressed, time: 0.0 };
        assert!(by_user(&button(Button::Power, true)));
        assert!(!by_user(&button(Button::Power, false)), "睡前的放開不算");
        assert!(by_user(&button(Button::Cover, false)), "皮套打開");
        assert!(!by_user(&button(Button::Cover, true)));
        assert!(by_user(&Input::Touch { id: 0, phase: Phase::Down, point: Point::new(1, 1), time: 0.0 }));
        assert!(!by_user(&Input::Orientation(1)));
        assert!(by_user(&Input::Usb(true)), "接上電腦會叫醒");
        assert!(!by_user(&Input::Usb(false)));
        assert!(holds_power(&button(Button::Power, true), false));
        assert!(!holds_power(&button(Button::Power, false), true));
        assert!(holds_power(&button(Button::Forward, true), true));
    }
}
