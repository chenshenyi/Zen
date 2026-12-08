//! 上方列（返回、標題、時間與電量、按鈕）與下方的翻頁列。

use super::hits::Hits;
use super::text::{Align, icon, label};
use crate::app::{Context, Status};
use crate::base::geometry::Rect;
use crate::base::numeric::round;
use crate::render::graphics::Canvas;
use crate::render::icons::Icon;
use crate::ui::theme::{BAR_HEIGHT, BLACK, GRAY, ICON_SIZE, PADDING, SMALL_SIZE, THICK, TITLE_SIZE, WHITE};

/// 狀態列的文字：「09:41　80%」，充電中加「+」
#[must_use]
pub fn status_text(status: Status) -> String {
    let mut parts = Vec::new();
    if let Some((hour, minute)) = status.clock {
        parts.push(format!("{hour:02}:{minute:02}"));
    }
    if let Some(battery) = status.battery {
        parts.push(format!("{battery}%{}", if status.charging { "+" } else { "" }));
    }
    parts.join("　")
}

/// 上方列；`buttons` 由左到右排在右側
pub fn top_bar<T: Clone>(
    canvas: &mut Canvas,
    context: &Context,
    rect: Rect,
    (back, title): (Option<T>, &str),
    buttons: &[(Icon, T)],
    hits: &mut Hits<T>,
) {
    canvas.fill_rect(rect, WHITE);
    let (inner, line) = rect.split_bottom(THICK);
    canvas.fill_rect(line, BLACK);
    let mut remaining = inner;
    if let Some(target) = back {
        let (button, after) = remaining.split_left(BAR_HEIGHT);
        icon(canvas, &context.icons, Icon::Back, button, ICON_SIZE, BLACK);
        hits.push(button, target);
        remaining = after;
    } else {
        remaining = remaining.split_left(PADDING).1;
    }
    for (which, target) in buttons.iter().rev() {
        let (before, button) = remaining.split_right(BAR_HEIGHT);
        icon(canvas, &context.icons, *which, button, ICON_SIZE, BLACK);
        hits.push(button, target.clone());
        remaining = before;
    }
    let status = status_text(context.status);
    if !status.is_empty() {
        let width = round(context.font.width(&status, SMALL_SIZE));
        let (before, area) = remaining.split_right(width + PADDING);
        label(canvas, &context.font, &status, area, (SMALL_SIZE, GRAY, Align::Left));
        remaining = before;
    }
    label(canvas, &context.font, title, remaining.split_right(PADDING).0, (TITLE_SIZE, BLACK, Align::Left));
}

/// 下方的翻頁列：左邊說明文字，右邊「‹ 2／5 ›」（只有一頁時不畫箭頭）
pub fn pager<T: Clone>(
    canvas: &mut Canvas,
    context: &Context,
    rect: Rect,
    (info, page, pages): (&str, usize, usize),
    (previous, next): (T, T),
    hits: &mut Hits<T>,
) {
    canvas.fill_rect(rect, WHITE);
    let (line, inner) = rect.split_top(THICK);
    canvas.fill_rect(line, BLACK);
    let mut remaining = inner.split_left(PADDING).1;
    if pages > 1 {
        let (before, forward) = remaining.split_right(BAR_HEIGHT);
        let counter = format!("{}／{pages}", page + 1);
        let width = round(context.font.width(&counter, SMALL_SIZE));
        let (before, number) = before.split_right(width + PADDING);
        let (before, backward) = before.split_right(BAR_HEIGHT);
        let shade = |enabled: bool| if enabled { BLACK } else { GRAY };
        icon(canvas, &context.icons, Icon::ChevronLeft, backward, ICON_SIZE, shade(page > 0));
        label(canvas, &context.font, &counter, number, (SMALL_SIZE, BLACK, Align::Center));
        icon(canvas, &context.icons, Icon::ChevronRight, forward, ICON_SIZE, shade(page + 1 < pages));
        hits.push(backward, previous);
        hits.push(forward, next);
        remaining = before;
    }
    label(canvas, &context.font, info, remaining, (SMALL_SIZE, GRAY, Align::Left));
}
