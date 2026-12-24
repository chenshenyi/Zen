//! 演出清單模式的書單：照清單的場次與曲序列出，不理會書庫的排序與篩選。

use std::mem;

use crate::app::Context;
use crate::base::geometry::Rect;
use crate::data::library::Book;
use crate::render::graphics::Canvas;
use crate::ui::theme::{BLACK, BODY_SIZE, PADDING, ROW_HEIGHT, THIN};
use crate::ui::widgets::text::{Align, label};

use super::rows::book_row;

/// 場次標題那一列的高度
const HEADING: i32 = 110;

#[derive(Debug, Clone, Copy)]
pub enum Line<'a> {
    Heading(&'a str),
    /// 第幾個場次的第幾首
    Piece {
        section: usize,
        index: usize,
        book: &'a Book,
    },
}

/// 依高度分頁：場次標題不落在頁尾；一個場次跨頁時下一頁重複標題
#[must_use]
pub fn pages(context: &Context, height: i32) -> Vec<Vec<Line<'_>>> {
    let mut pages: Vec<Vec<Line<'_>>> = Vec::new();
    let mut page = Vec::new();
    let mut used = 0;
    for (section, found) in context.library.setlist.sections.iter().enumerate() {
        let mut headed = false;
        for (index, piece) in found.books.iter().enumerate() {
            let Some(book) = context.library.book(&piece.id) else { continue };
            let needed = ROW_HEIGHT + if headed { 0 } else { HEADING };
            if used + needed > height && !page.is_empty() {
                pages.push(mem::take(&mut page));
                used = 0;
                headed = false;
            }
            if !headed {
                page.push(Line::Heading(&found.name));
                used += HEADING;
                headed = true;
            }
            page.push(Line::Piece { section, index, book });
            used += ROW_HEIGHT;
        }
    }
    if !page.is_empty() {
        pages.push(page);
    }
    pages
}

/// 畫一頁，回傳每首點得到的範圍
pub fn draw(canvas: &mut Canvas, context: &Context, list: Rect, lines: &[Line<'_>]) -> Vec<(Rect, usize, usize)> {
    let mut remaining = list;
    let mut targets = Vec::new();
    for (position, line) in lines.iter().enumerate() {
        match *line {
            Line::Heading(name) => {
                let (row, after) = remaining.split_top(HEADING);
                remaining = after;
                let text = row.inset_horizontal(PADDING);
                label(canvas, &context.font, name, text, (BODY_SIZE, BLACK, Align::Center));
                canvas.fill_rect(row.split_bottom(THIN).1.inset_horizontal(PADDING), BLACK);
            }
            Line::Piece { section, index, book } => {
                let (row, after) = remaining.split_top(ROW_HEIGHT);
                remaining = after;
                let closing = !matches!(lines.get(position + 1), Some(Line::Piece { .. }));
                book_row(canvas, context, row, book, closing);
                targets.push((row, section, index));
            }
        }
    }
    targets
}
