//! 休眠畫面：休眠時電子紙停在最後送出的內容，所以先換成這一頁，不讓時鐘、電量停在舊的值。

use crate::app::Context;
use crate::base::geometry::Rect;
use crate::base::numeric::quotient;
use crate::render::graphics::Canvas;
use crate::ui::theme::{BAR_HEIGHT, BLACK, GRAY, SMALL_SIZE};
use crate::ui::widgets::text::{Align, label};

const NAME_SIZE: f32 = 96.0;

pub fn draw(canvas: &mut Canvas, context: &Context) {
    let screen = canvas.rect();
    let center = screen.center();
    let name = Rect::new(screen.left, center.y - BAR_HEIGHT * 2, screen.right, center.y - quotient(BAR_HEIGHT, 2));
    label(canvas, &context.font, "Zen", name, (NAME_SIZE, BLACK, Align::Center));
    let hint = Rect::new(screen.left, center.y, screen.right, center.y + BAR_HEIGHT);
    label(canvas, &context.font, "休眠中・按電源鍵喚醒", hint, (SMALL_SIZE, GRAY, Align::Center));
}
