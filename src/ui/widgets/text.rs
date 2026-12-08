//! 在矩形裡放一行文字或一個圖示。

use crate::base::geometry::{Point, Rect};
use crate::base::numeric::{f32_from_i32, index, multiply_add, quotient, round};
use crate::render::graphics::Canvas;
use crate::render::icons::{Icon, Icons};
use crate::render::text::Font;
use crate::render::text::font::width_of;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// 文字在 `rect` 裡垂直置中時的基線
#[must_use]
pub fn baseline(font: &Font, size: f32, rect: Rect) -> i32 {
    let metrics = font.metrics(size);
    rect.top + round(multiply_add(f32_from_i32(rect.height()) - metrics.ascent - metrics.descent, 0.5, metrics.ascent))
}

/// 一行文字，放不下時截斷加「…」；回傳實際佔的寬度
pub fn label(canvas: &mut Canvas, font: &Font, text: &str, rect: Rect, style: (f32, u8, Align)) -> i32 {
    let (size, gray, align) = style;
    let fitted = font.fit(text, size, rect.width());
    let placed = font.shape(&fitted, size);
    let width = width_of(&placed);
    let x = match align {
        Align::Left => rect.left,
        Align::Center => rect.left + quotient(rect.width() - width, 2),
        Align::Right => rect.right - width,
    };
    font.draw(canvas, &placed, Point::new(x, baseline(font, size, rect)), size, gray);
    width
}

/// 圖示畫在 `rect` 的正中央
pub fn icon(canvas: &mut Canvas, icons: &Icons, which: Icon, rect: Rect, size: i32, gray: u8) {
    let mask = icons.get(which, index(size));
    let center = rect.center();
    canvas.draw_mask(&mask, Point::new(center.x - quotient(size, 2), center.y - quotient(size, 2)), gray);
}
