//! 上方列（返回、標題、時間與電量、按鈕；清單用的不畫時間與電量）與下方的翻頁列。

use super::hits::Hits;
use super::text::{Align, icon, label};
use crate::app::{Context, Status};
use crate::base::geometry::Rect;
use crate::base::numeric::{quotient, round};
use crate::render::graphics::Canvas;
use crate::render::icons::Icon;
use crate::ui::theme::{BAR_HEIGHT, BLACK, GRAY, ICON_SIZE, PADDING, SMALL_SIZE, THICK, TITLE_SIZE, WHITE};

/// 電量在這以下（沒在充電）時狀態列提醒「電量低」
pub const LOW_BATTERY: u8 = 15;
/// 電池圖示：本體寬高、右邊正極的寬、外框粗細（像素）
const BATTERY: (i32, i32) = (46, 26);
const BATTERY_NUB: i32 = 5;
const BATTERY_BORDER: i32 = 3;
/// 狀態列各段之間的空隙
const STATUS_GAP: i32 = 12;

/// 狀態列的文字：時間「09:41」與電量「80%」（充電中加「+」，電量低時前面加「電量低」）；電量前面另畫電池圖示
#[must_use]
pub fn status_text(status: Status) -> (Option<String>, Option<String>) {
    let clock = status.clock.map(|(hour, minute)| format!("{hour:02}:{minute:02}"));
    let battery = status.battery.map(|battery| {
        let low = if battery <= LOW_BATTERY && !status.charging { "電量低 " } else { "" };
        format!("{low}{battery}%{}", if status.charging { "+" } else { "" })
    });
    (clock, battery)
}

/// 電池圖示：外框、右邊的正極，裡面依電量（0～100）填滿；在 `area` 裡垂直置中、靠左
pub fn battery_icon(canvas: &mut Canvas, area: Rect, level: u8, gray: u8) {
    let (width, height) = BATTERY;
    let top = area.top + quotient(area.height() - height, 2);
    let body = Rect::sized(area.left, top, width, height);
    canvas.fill_rect(body, gray);
    canvas.fill_rect(body.inset(BATTERY_BORDER), WHITE);
    let nub_height = quotient(height, 2);
    canvas.fill_rect(Rect::sized(body.right, top + quotient(height - nub_height, 2), BATTERY_NUB, nub_height), gray);
    let inner = body.inset(BATTERY_BORDER * 2);
    let filled = quotient(inner.width() * i32::from(level.min(100)), 100);
    canvas.fill_rect(inner.split_left(filled).0, gray);
}

/// 狀態列整段的寬度
fn status_width(context: &Context, (clock, battery): (&Option<String>, &Option<String>)) -> i32 {
    let text = |text: &Option<String>| text.as_ref().map_or(0, |text| round(context.font.width(text, SMALL_SIZE)));
    let mut width = text(clock) + text(battery);
    if battery.is_some() {
        width += BATTERY.0 + BATTERY_NUB + STATUS_GAP;
        if clock.is_some() {
            width += STATUS_GAP * 2;
        }
    }
    width
}

/// 上方列；`buttons` 由左到右排在右側，按鈕左邊是時間與電量
pub fn top_bar<T: Clone>(
    canvas: &mut Canvas,
    context: &Context,
    rect: Rect,
    heading: (Option<T>, &str),
    buttons: &[(Icon, T)],
    hits: &mut Hits<T>,
) {
    draw_bar(canvas, context, rect, heading, (buttons, None), hits, true);
}

/// 不畫時間與電量的上方列；`selected` 是 `buttons` 裡目前所在的那一個（反白，點了不算）
pub fn plain_bar<T: Clone>(
    canvas: &mut Canvas,
    context: &Context,
    rect: Rect,
    heading: (Option<T>, &str),
    (buttons, selected): (&[(Icon, T)], Option<usize>),
    hits: &mut Hits<T>,
) {
    draw_bar(canvas, context, rect, heading, (buttons, selected), hits, false);
}

fn draw_bar<T: Clone>(
    canvas: &mut Canvas,
    context: &Context,
    rect: Rect,
    (back, title): (Option<T>, &str),
    (buttons, selected): (&[(Icon, T)], Option<usize>),
    hits: &mut Hits<T>,
    status: bool,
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
    for (position, (which, target)) in buttons.iter().enumerate().rev() {
        let (before, button) = remaining.split_right(BAR_HEIGHT);
        if selected == Some(position) {
            canvas.fill_rect(button.inset(THICK * 2), BLACK);
            icon(canvas, &context.icons, *which, button, ICON_SIZE, WHITE);
        } else {
            icon(canvas, &context.icons, *which, button, ICON_SIZE, BLACK);
            hits.push(button, target.clone());
        }
        remaining = before;
    }
    let (clock, battery) = if status { status_text(context.status) } else { (None, None) };
    let width = status_width(context, (&clock, &battery));
    if width > 0 {
        let (before, mut area) = remaining.split_right(width + PADDING);
        if let Some(clock) = clock {
            let used = label(canvas, &context.font, &clock, area, (SMALL_SIZE, GRAY, Align::Left));
            area = area.split_left(used + STATUS_GAP * 2).1;
        }
        if let (Some(battery), Some(level)) = (battery, context.status.battery) {
            battery_icon(canvas, area, level, GRAY);
            area = area.split_left(BATTERY.0 + BATTERY_NUB + STATUS_GAP).1;
            label(canvas, &context.font, &battery, area, (SMALL_SIZE, GRAY, Align::Left));
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_shows_clock_battery_and_warns_when_low() {
        let status = Status { battery: Some(80), charging: false, clock: Some((9, 5)) };
        let text = |shown| {
            let (clock, battery) = status_text(shown);
            (clock.unwrap_or_default(), battery.unwrap_or_default())
        };
        assert_eq!(text(status), ("09:05".to_owned(), "80%".to_owned()));
        assert_eq!(text(Status { battery: Some(12), ..status }).1, "電量低 12%");
        assert_eq!(text(Status { battery: Some(12), charging: true, ..status }).1, "12%+");
        assert_eq!(text(Status { battery: None, ..status }).1, "");
    }

    #[test]
    fn the_battery_icon_fills_with_the_level() {
        let mut canvas = Canvas::new(80, 40, WHITE);
        battery_icon(&mut canvas, Rect::sized(0, 0, 80, 40), 50, BLACK);
        let at = |x: usize| canvas.pixel(x, 20);
        assert_eq!(at(1), BLACK, "外框");
        assert_eq!(at(10), BLACK, "左半填滿");
        assert_eq!(at(38), WHITE, "右半是空的");
        assert_eq!(at(48), BLACK, "正極");
    }
}
