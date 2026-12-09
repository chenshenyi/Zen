//! 接上電腦：問要不要連線（分享儲存空間），與連線中停在螢幕上的那一頁。
//! 連線時 Zen 結束，由啟動腳本卸載儲存空間、交給電腦；拔線或在電腦上退出後再開 Zen（`docs/hardware.md`「連線到電腦」）。

use crate::app::{Action, Command, Context, Screen};
use crate::base::geometry::Rect;
use crate::base::numeric::quotient;
use crate::input::Button;
use crate::input::gesture::Gesture;
use crate::render::graphics::Canvas;
use crate::ui::theme::{BAR_HEIGHT, BLACK, BODY_SIZE, GRAY, PADDING, SMALL_SIZE, THICK, TITLE_SIZE};
use crate::ui::widgets::panel::panel;
use crate::ui::widgets::text::{Align, label};

const WIDTH: i32 = 1000;
const BUTTON_WIDTH: i32 = 260;
const BUTTON_HEIGHT: i32 = 110;
const NAME_SIZE: f32 = 96.0;

/// 對話框、「連線」與「不要」按鈕的位置（畫面中央）
#[must_use]
pub fn layout(screen: Rect) -> (Rect, Rect, Rect) {
    let width = WIDTH.min(screen.width() - PADDING * 2);
    let height = BAR_HEIGHT * 2 + BUTTON_HEIGHT + PADDING * 2;
    let center = screen.center();
    let frame = Rect::sized(center.x - quotient(width, 2), center.y - quotient(height, 2), width, height);
    let row = frame.inset(PADDING).split_bottom(BUTTON_HEIGHT).1;
    let (rest, connect) = row.split_right(BUTTON_WIDTH);
    let cancel = rest.split_right(PADDING).0.split_right(BUTTON_WIDTH).1;
    (frame, connect, cancel)
}

/// 外框按鈕：`filled` 是主要動作（黑底白字）
fn button(canvas: &mut Canvas, context: &Context, text: &str, rect: Rect, filled: bool) {
    canvas.fill_rect(rect, BLACK);
    let gray = if filled { u8::MAX } else { BLACK };
    if !filled {
        canvas.fill_rect(rect.inset(THICK), u8::MAX);
    }
    label(canvas, &context.font, text, rect, (BODY_SIZE, gray, Align::Center));
}

#[derive(Debug, Default)]
pub struct UsbPrompt;

impl UsbPrompt {
    /// 給 `App::with_usb_prompt`
    #[must_use]
    pub fn boxed() -> Box<dyn Screen> {
        Box::new(Self)
    }
}

impl Screen for UsbPrompt {
    fn draw(&mut self, canvas: &mut Canvas, context: &Context) {
        let (frame, connect, cancel) = layout(canvas.rect());
        panel(canvas, frame);
        let inner = frame.inset(PADDING);
        let (title, rest) = inner.split_top(quotient(BAR_HEIGHT, 2) + PADDING);
        label(canvas, &context.font, "連線到電腦？", title, (BODY_SIZE, BLACK, Align::Left));
        let detail = rest.split_top(quotient(BAR_HEIGHT, 2)).0;
        let text = "連線時 Zen 會暫停；在電腦上退出或拔線後回來";
        label(canvas, &context.font, text, detail, (SMALL_SIZE, GRAY, Align::Left));
        button(canvas, context, "不要", cancel, false);
        button(canvas, context, "連線", connect, true);
    }

    fn handle(&mut self, gesture: Gesture, _context: &mut Context, canvas: &mut Canvas) -> Vec<Command> {
        match gesture {
            Gesture::Tap(point) => {
                let (frame, connect, cancel) = layout(canvas.rect());
                let near = |rect: Rect| rect.inset(-quotient(PADDING, 2)).contains(point);
                if near(connect) {
                    vec![Command::Pop, Command::Act(Action::ShareUsb)]
                } else if near(cancel) || !frame.contains(point) {
                    vec![Command::Pop]
                } else {
                    Vec::new()
                }
            }
            Gesture::Button { button: Button::Backward, pressed: false } => vec![Command::Pop],
            Gesture::Hold(_)
            | Gesture::Swipe { .. }
            | Gesture::Pen { .. }
            | Gesture::Button { .. }
            | Gesture::Orientation(_)
            | Gesture::Press(_) => Vec::new(),
        }
    }

    fn is_overlay(&self) -> bool {
        true
    }

    fn closes_on_unplug(&self) -> bool {
        true
    }
}

/// 連線中的畫面：Zen 結束後電子紙一直停在這一頁，直到拔線或電腦退出、Zen 重新開起來
pub fn connected(canvas: &mut Canvas, context: &Context) {
    let screen = canvas.rect();
    let center = screen.center();
    let name = Rect::new(screen.left, center.y - BAR_HEIGHT * 2, screen.right, center.y - quotient(BAR_HEIGHT, 2));
    label(canvas, &context.font, "Zen", name, (NAME_SIZE, BLACK, Align::Center));
    let title = Rect::new(screen.left, center.y, screen.right, center.y + BAR_HEIGHT);
    label(canvas, &context.font, "已連線到電腦", title, (TITLE_SIZE, BLACK, Align::Center));
    let hint = Rect::new(screen.left, center.y + BAR_HEIGHT, screen.right, center.y + BAR_HEIGHT * 2);
    let text = "在電腦上退出 Kobo 或拔掉線後回到 Zen";
    label(canvas, &context.font, text, hint, (SMALL_SIZE, GRAY, Align::Center));
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;
    use crate::app::{App, Outcome, Platform};
    use crate::data::paths::Paths;
    use crate::input::{Input, Phase};
    use crate::render::text::Font;
    use crate::sim::Simulator;
    use crate::ui::home::Home;

    fn app(root: &Path) -> App<Simulator> {
        fs::create_dir_all(Paths::under(root).books).unwrap();
        let font = Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
        let simulator = Simulator::default();
        let context = Context::load(Paths::under(root), font, simulator.unix_time());
        App::new(simulator, context, Box::new(Home::default())).with_usb_prompt(UsbPrompt::boxed)
    }

    fn tap(app: &mut App<Simulator>, rect: Rect) {
        let (point, time) = (rect.center(), app.platform().elapsed);
        app.input(Input::Touch { id: 0, phase: Phase::Down, point, time });
        app.input(Input::Touch { id: 0, phase: Phase::Up, point, time: time + 0.05 });
        app.platform_mut().elapsed += 1.0;
    }

    fn screen(app: &App<Simulator>) -> Rect {
        let (width, height) = app.platform().size();
        Rect::sized(0, 0, i32::try_from(width).unwrap(), i32::try_from(height).unwrap())
    }

    #[test]
    fn plugging_in_asks_and_connect_ends_zen_for_sharing() {
        let temporary = tempfile::tempdir().unwrap();
        let mut app = app(temporary.path());
        let (_, connect, cancel) = layout(screen(&app));
        app.input(Input::Usb(true));
        tap(&mut app, cancel);
        assert_eq!(app.outcome(), None, "不要：留在 Zen");
        app.input(Input::Usb(true));
        app.input(Input::Usb(true));
        app.input(Input::Usb(false));
        tap(&mut app, connect);
        assert_eq!(app.outcome(), None, "拔線時詢問自己關掉，再點同一處不會連線");
        app.input(Input::Usb(true));
        tap(&mut app, connect);
        assert_eq!(app.outcome(), Some(Outcome::ShareUsb));
    }
}
