//! 演出清單模式：先列出各場演出，點進去才是那一場的節與曲序；不理會書庫的排序與篩選。

use std::mem;

use crate::app::Context;
use crate::base::geometry::Rect;
use crate::base::numeric::quotient;
use crate::data::library::Book;
use crate::data::library::setlist::Concert;
use crate::render::graphics::Canvas;
use crate::ui::theme::{BLACK, BODY_SIZE, GRAY, LIGHT_GRAY, PADDING, ROW_HEIGHT, SMALL_SIZE, THIN};
use crate::ui::widgets::text::{Align, label};

use super::rows::book_row;

/// 節標題那一列的高度
const PART: i32 = 80;
/// 演出列表第二行的高度
const SMALL_ROW: i32 = 60;

#[derive(Debug, Clone)]
pub enum Line<'a> {
    /// 節的標題；只有一個沒有名稱的節時不列
    Part(String),
    /// 這一場的第幾首（整場連續編號）
    Piece { index: usize, book: &'a Book },
}

/// 演出列表的一列：名稱與節數、首數
pub fn concert_row(canvas: &mut Canvas, context: &Context, row: Rect, concert: &Concert, last: bool) {
    let (top, bottom) = row.inset_horizontal(PADDING).split_top(quotient(ROW_HEIGHT * 3, 5));
    label(canvas, &context.font, &concert.name, top, (BODY_SIZE, BLACK, Align::Left));
    let pieces = concert.pieces().count();
    let detail = if concert.sections.len() > 1 {
        format!("{} 節　{pieces} 首", concert.sections.len())
    } else {
        format!("{pieces} 首")
    };
    label(canvas, &context.font, &detail, bottom.split_top(SMALL_ROW).0, (SMALL_SIZE, GRAY, Align::Left));
    if !last {
        canvas.fill_rect(row.split_bottom(THIN).1.inset_horizontal(PADDING), LIGHT_GRAY);
    }
}

/// 一場依高度分頁：節標題不落在頁尾；一節跨頁時下一頁重複標題
#[must_use]
pub fn pages<'a>(context: &'a Context, concert: &Concert, height: i32) -> Vec<Vec<Line<'a>>> {
    let mut pages: Vec<Vec<Line<'_>>> = Vec::new();
    let mut page = Vec::new();
    let mut used = 0;
    let mut index = 0;
    for (part, section) in concert.sections.iter().enumerate() {
        let title = match section.name.as_str() {
            "" if concert.sections.len() > 1 => Some(format!("第 {} 節", part + 1)),
            "" => None,
            name => Some(name.to_owned()),
        };
        let mut parted = false;
        for piece in &section.books {
            let at = index;
            index += 1;
            let Some(book) = context.library.book(&piece.id) else { continue };
            let part_height = if title.is_some() && !parted { PART } else { 0 };
            if used + ROW_HEIGHT + part_height > height && !page.is_empty() {
                pages.push(mem::take(&mut page));
                used = 0;
                parted = false;
            }
            if !parted {
                if let Some(title) = &title {
                    page.push(Line::Part(title.clone()));
                    used += PART;
                }
                parted = true;
            }
            page.push(Line::Piece { index: at, book });
            used += ROW_HEIGHT;
        }
    }
    if !page.is_empty() {
        pages.push(page);
    }
    pages
}

/// 畫一頁，回傳每首點得到的範圍
pub fn draw(canvas: &mut Canvas, context: &Context, list: Rect, lines: &[Line<'_>]) -> Vec<(Rect, usize)> {
    let mut remaining = list;
    let mut targets = Vec::new();
    for (position, line) in lines.iter().enumerate() {
        match line {
            Line::Part(name) => {
                let (row, after) = remaining.split_top(PART);
                remaining = after;
                label(canvas, &context.font, name, row.inset_horizontal(PADDING), (SMALL_SIZE, GRAY, Align::Left));
            }
            &Line::Piece { index, book } => {
                let (row, after) = remaining.split_top(ROW_HEIGHT);
                remaining = after;
                let closing = !matches!(lines.get(position + 1), Some(Line::Piece { .. }));
                book_row(canvas, context, row, book, closing);
                targets.push((row, index));
            }
        }
    }
    targets
}
