//! 訊息框：畫面中央一個框，標題與說明；點任何地方關閉。

use crate::app::{Command, Context, Screen};
use crate::base::geometry::Rect;
use crate::base::numeric::quotient;
use crate::input::gesture::Gesture;
use crate::render::graphics::Canvas;
use crate::ui::theme::{BAR_HEIGHT, BLACK, BODY_SIZE, GRAY, PADDING, SMALL_SIZE};
use crate::ui::widgets::panel::panel;
use crate::ui::widgets::text::{Align, label};

const WIDTH: i32 = 1000;

#[derive(Debug)]
pub struct Notice {
    title: String,
    detail: String,
}

impl Notice {
    #[must_use]
    pub fn new(title: &str, detail: &str) -> Self {
        Self { title: title.to_owned(), detail: detail.to_owned() }
    }
}

impl Screen for Notice {
    fn draw(&mut self, canvas: &mut Canvas, context: &Context) {
        let screen = canvas.rect();
        let width = WIDTH.min(screen.width() - PADDING * 2);
        let height = BAR_HEIGHT * 2 + PADDING;
        let center = screen.center();
        let frame = Rect::sized(center.x - quotient(width, 2), center.y - quotient(height, 2), width, height);
        panel(canvas, frame);
        let inner = frame.inset(quotient(PADDING, 2)).inset_horizontal(quotient(PADDING, 2));
        let (title, detail) = inner.split_top(BAR_HEIGHT);
        label(canvas, &context.font, &self.title, title, (BODY_SIZE, BLACK, Align::Left));
        label(canvas, &context.font, &self.detail, detail.split_top(BAR_HEIGHT).0, (SMALL_SIZE, GRAY, Align::Left));
    }

    fn handle(&mut self, gesture: Gesture, _context: &mut Context, _canvas: &mut Canvas) -> Vec<Command> {
        match gesture {
            Gesture::Tap(_) | Gesture::Hold(_) | Gesture::Swipe { .. } | Gesture::Button { pressed: false, .. } => {
                vec![Command::Pop]
            }
            Gesture::Pen { .. } | Gesture::Button { .. } | Gesture::Orientation(_) | Gesture::Press(_) => Vec::new(),
        }
    }

    fn is_overlay(&self) -> bool {
        true
    }
}
