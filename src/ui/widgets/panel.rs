//! 疊在畫面上的框：白底黑框。

use crate::base::geometry::Rect;
use crate::render::graphics::Canvas;
use crate::ui::theme::{BLACK, THICK, WHITE};

pub fn panel(canvas: &mut Canvas, rect: Rect) {
    canvas.fill_rect(rect.inset(-THICK), BLACK);
    canvas.fill_rect(rect, WHITE);
}
