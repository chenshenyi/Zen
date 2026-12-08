//! 書庫的一列：書名，下方是作者與格式，右邊是閱讀進度。

use crate::app::Context;
use crate::base::geometry::Rect;
use crate::base::numeric::{f32_from_i32, quotient, round};
use crate::data::library::{Book, Progress};
use crate::render::graphics::Canvas;
use crate::ui::theme::{BLACK, BODY_SIZE, GRAY, LIGHT_GRAY, PADDING, SMALL_SIZE, THIN};
use crate::ui::widgets::text::{Align, label};

/// 右邊進度欄的寬度
const PROGRESS_WIDTH: i32 = 200;
const PROGRESS_BAR: i32 = 8;

/// 進度的文字：沒打開過是「新書」、讀完是「讀完」，其他是百分比
#[must_use]
pub fn progress_text(progress: Option<&Progress>) -> String {
    match progress {
        None => "新書".to_owned(),
        Some(progress) if progress.finished => "讀完".to_owned(),
        Some(progress) => format!("{}%", progress.percent()),
    }
}

pub fn book_row(canvas: &mut Canvas, context: &Context, rect: Rect, book: &Book, last: bool) {
    let progress = context.library.progress.get(&book.id);
    let inner = rect.inset_horizontal(PADDING);
    let (words, status) = inner.split_right(PROGRESS_WIDTH);
    let words = words.split_right(PADDING).0;
    let (title, detail) = words
        .inset(quotient(PADDING, 2))
        .inset_horizontal(-quotient(PADDING, 2))
        .split_top(quotient(rect.height() - PADDING, 2) + 8);
    label(canvas, &context.font, &book.title, title, (BODY_SIZE, BLACK, Align::Left));
    let detail_text = if book.author.is_empty() {
        book.kind.label().to_owned()
    } else {
        format!("{}　·　{}", book.author, book.kind.label())
    };
    label(canvas, &context.font, &detail_text, detail, (SMALL_SIZE, GRAY, Align::Left));
    let number = Rect::new(status.left, title.top, status.right, title.bottom);
    let bar_area = Rect::new(status.left, detail.top, status.right, detail.bottom);
    label(canvas, &context.font, &progress_text(progress), number, (SMALL_SIZE, GRAY, Align::Right));
    if let Some(progress) = progress.filter(|progress| !progress.finished && progress.fraction > 0.0) {
        let top = bar_area.center().y - quotient(PROGRESS_BAR, 2);
        let bar = Rect::new(bar_area.left + PADDING, top, bar_area.right, top + PROGRESS_BAR);
        canvas.fill_rect(bar, LIGHT_GRAY);
        let filled = round(f32_from_i32(bar.width()) * progress.fraction.clamp(0.0, 1.0));
        canvas.fill_rect(Rect::new(bar.left, bar.top, bar.left + filled, bar.bottom), BLACK);
    }
    if !last {
        canvas.fill_rect(rect.split_bottom(THIN).1.inset_horizontal(PADDING), LIGHT_GRAY);
    }
}
