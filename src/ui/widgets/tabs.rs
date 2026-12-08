//! 閱讀畫面下方的分頁列（圖示加名稱，平均分寬）與上面的進度條（點一下跳到那個位置）。

use super::hits::Hits;
use super::text::{Align, icon, label};
use crate::app::Context;
use crate::base::geometry::Rect;
use crate::base::numeric::{f32_from_i32, quotient, round};
use crate::render::graphics::Canvas;
use crate::render::icons::Icon;
use crate::ui::theme::{BLACK, GRAY, ICON_SIZE, LIGHT_GRAY, PADDING, SMALL_SIZE, THICK, THIN, WHITE};

/// 分頁列裡名稱那一行的高度
const CAPTION: i32 = 44;
const TRACK_HEIGHT: i32 = 12;
const KNOB: i32 = 36;

/// 分頁列：`tabs` 由左到右平均分寬，圖示在上、名稱在下
pub fn tab_bar<T: Clone>(
    canvas: &mut Canvas,
    context: &Context,
    rect: Rect,
    tabs: &[(Icon, &str, T)],
    hits: &mut Hits<T>,
) {
    canvas.fill_rect(rect, WHITE);
    let (line, inner) = rect.split_top(THICK);
    canvas.fill_rect(line, BLACK);
    let count = i32::try_from(tabs.len()).unwrap_or(1).max(1);
    for (position, (which, name, target)) in (0..).zip(tabs) {
        let left = inner.left + quotient(inner.width() * position, count);
        let right = inner.left + quotient(inner.width() * (position + 1), count);
        let cell = Rect::new(left, inner.top, right, inner.bottom);
        let (picture, caption) = cell.split_bottom(CAPTION + THIN * 4);
        icon(canvas, &context.icons, *which, picture.split_top(THIN * 4).1, ICON_SIZE, BLACK);
        label(canvas, &context.font, name, caption.split_top(CAPTION).0, (SMALL_SIZE, BLACK, Align::Center));
        hits.push(cell, target.clone());
    }
}

/// 進度條：左邊 `info`（例如「37%」），右邊可點的軌道，填到 `fraction`（0～1）；回傳軌道的範圍（換算點的位置）
pub fn progress_bar<T: Clone>(
    canvas: &mut Canvas,
    context: &Context,
    rect: Rect,
    (fraction, info): (f32, &str),
    target: T,
    hits: &mut Hits<T>,
) -> Rect {
    canvas.fill_rect(rect, WHITE);
    let (line, inner) = rect.split_top(THICK);
    canvas.fill_rect(line, BLACK);
    let inner = inner.inset_horizontal(PADDING);
    let width = round(context.font.width("100%", SMALL_SIZE)) + PADDING;
    let (text, area) = inner.split_left(width);
    label(canvas, &context.font, info, text, (SMALL_SIZE, GRAY, Align::Left));
    let track_area = area.inset_horizontal(quotient(KNOB, 2));
    let middle = track_area.center().y;
    let track = Rect::new(track_area.left, middle - quotient(TRACK_HEIGHT, 2), track_area.right, {
        middle + quotient(TRACK_HEIGHT, 2)
    });
    canvas.fill_rect(track, LIGHT_GRAY);
    let filled = track.left + round(f32_from_i32(track.width()) * fraction.clamp(0.0, 1.0));
    canvas.fill_rect(Rect::new(track.left, track.top, filled, track.bottom), BLACK);
    let knob = Rect::sized(filled - quotient(KNOB, 2), middle - quotient(KNOB, 2), KNOB, KNOB);
    canvas.fill_rect(knob, BLACK);
    canvas.fill_rect(knob.inset(THICK + THIN), WHITE);
    hits.push(area, target);
    track
}

/// 點在軌道上的位置換成比例（0～1）
#[must_use]
pub fn fraction_at(track: Rect, x: i32) -> f32 {
    (f32_from_i32(x - track.left) / f32_from_i32(track.width().max(1))).clamp(0.0, 1.0)
}
