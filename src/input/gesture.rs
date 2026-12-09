//! 從觸控組出手勢：點一下、長按、滑動。只追蹤第一根手指；手寫筆與按鍵原樣往下傳。
//! 手勢在手指抬起時才判斷（只有「按下」在碰到時就送，給要立刻反應的按鈕），距離以公釐換算成像素（螢幕 300 DPI）。

use super::{Button, Input, Phase, Seconds};
use crate::base::geometry::Point;

/// 手指移動不超過這個距離（像素）算是沒動：約 3 公釐
const TAP_SLOP: i64 = 36;
/// 按住超過這麼久（秒）算長按
const HOLD_TIME: Seconds = 0.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gesture {
    /// 手指剛碰到（之後抬起時照樣送點一下、長按或滑動）
    Press(Point),
    Tap(Point),
    Hold(Point),
    Swipe {
        direction: Direction,
        start: Point,
        end: Point,
    },
    Pen {
        phase: Phase,
        point: Point,
        pressure: f32,
        time: Seconds,
    },
    Button {
        button: Button,
        pressed: bool,
    },
    Orientation(u8),
}

#[derive(Debug, Clone, Copy)]
struct Contact {
    id: i32,
    start: Point,
    last: Point,
    since: Seconds,
}

#[derive(Debug, Default)]
pub struct Recognizer {
    contact: Option<Contact>,
}

impl Recognizer {
    /// 送進一個原始事件；組成手勢時回傳
    pub fn feed(&mut self, input: Input) -> Option<Gesture> {
        match input {
            Input::Touch { id, phase, point, time } => self.touch(id, phase, point, time),
            Input::Pen { phase, point, pressure, time } => Some(Gesture::Pen { phase, point, pressure, time }),
            Input::Button { button, pressed, .. } => Some(Gesture::Button { button, pressed }),
            Input::Orientation(orientation) => Some(Gesture::Orientation(orientation)),
            // App 自己處理（問要不要連線到電腦），不是手勢
            Input::Usb(_) => None,
        }
    }

    fn touch(&mut self, id: i32, phase: Phase, point: Point, time: Seconds) -> Option<Gesture> {
        match phase {
            Phase::Down => {
                if self.contact.is_none() {
                    self.contact = Some(Contact { id, start: point, last: point, since: time });
                    return Some(Gesture::Press(point));
                }
                None
            }
            Phase::Move => {
                if let Some(contact) = self.contact.as_mut().filter(|contact| contact.id == id) {
                    contact.last = point;
                }
                None
            }
            Phase::Up => {
                let contact = self.contact.filter(|contact| contact.id == id)?;
                self.contact = None;
                Some(classify(contact.start, point, time - contact.since))
            }
        }
    }
}

fn classify(start: Point, end: Point, duration: Seconds) -> Gesture {
    if start.distance_squared(end) <= TAP_SLOP * TAP_SLOP {
        return if duration >= HOLD_TIME { Gesture::Hold(start) } else { Gesture::Tap(start) };
    }
    let (dx, dy) = (end.x - start.x, end.y - start.y);
    let direction = if dx.abs() >= dy.abs() {
        if dx < 0 { Direction::Left } else { Direction::Right }
    } else if dy < 0 {
        Direction::Up
    } else {
        Direction::Down
    };
    Gesture::Swipe { direction, start, end }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(recognizer: &mut Recognizer, phase: Phase, x: i32, y: i32, time: Seconds) -> Option<Gesture> {
        recognizer.feed(Input::Touch { id: 0, phase, point: Point::new(x, y), time })
    }

    #[test]
    fn short_still_touches_are_taps_and_long_ones_are_holds() {
        let mut recognizer = Recognizer::default();
        assert_eq!(touch(&mut recognizer, Phase::Down, 100, 100, 0.0), Some(Gesture::Press(Point::new(100, 100))));
        assert_eq!(touch(&mut recognizer, Phase::Move, 105, 102, 0.05), None, "移動不送");
        assert_eq!(touch(&mut recognizer, Phase::Up, 110, 105, 0.1), Some(Gesture::Tap(Point::new(100, 100))));
        touch(&mut recognizer, Phase::Down, 100, 100, 1.0);
        assert_eq!(touch(&mut recognizer, Phase::Up, 100, 100, 1.8), Some(Gesture::Hold(Point::new(100, 100))));
    }

    #[test]
    fn moving_far_is_a_swipe_in_the_main_direction() {
        let mut recognizer = Recognizer::default();
        touch(&mut recognizer, Phase::Down, 800, 500, 0.0);
        touch(&mut recognizer, Phase::Move, 500, 520, 0.1);
        let swipe = touch(&mut recognizer, Phase::Up, 300, 540, 0.2);
        assert!(matches!(swipe, Some(Gesture::Swipe { direction: Direction::Left, .. })), "{swipe:?}");
        touch(&mut recognizer, Phase::Down, 500, 300, 1.0);
        let downward = touch(&mut recognizer, Phase::Up, 520, 900, 1.2);
        assert!(matches!(downward, Some(Gesture::Swipe { direction: Direction::Down, .. })), "{downward:?}");
    }

    #[test]
    fn a_second_finger_is_ignored() {
        let mut recognizer = Recognizer::default();
        touch(&mut recognizer, Phase::Down, 100, 100, 0.0);
        let second = recognizer.feed(Input::Touch { id: 1, phase: Phase::Up, point: Point::new(900, 900), time: 0.1 });
        assert_eq!(second, None);
        assert_eq!(touch(&mut recognizer, Phase::Up, 100, 100, 0.2), Some(Gesture::Tap(Point::new(100, 100))));
    }
}
