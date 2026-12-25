//! 演出清單模式的書單：照清單的場次、節與曲序列出，不理會書庫的排序與篩選。

use std::mem;

use crate::app::Context;
use crate::base::geometry::Rect;
use crate::data::library::Book;
use crate::render::graphics::Canvas;
use crate::ui::theme::{BLACK, BODY_SIZE, GRAY, PADDING, ROW_HEIGHT, SMALL_SIZE, THIN};
use crate::ui::widgets::text::{Align, label};

use super::rows::book_row;

/// 場次標題那一列的高度
const HEADING: i32 = 110;
/// 節標題那一列的高度
const PART: i32 = 80;

#[derive(Debug, Clone)]
pub enum Line<'a> {
    Heading(&'a str),
    /// 節的標題；只有一個沒有名稱的節時不列
    Part(String),
    /// 第幾個場次的第幾首（整場連續編號）
    Piece {
        concert: usize,
        index: usize,
        book: &'a Book,
    },
}

/// 依高度分頁：標題不落在頁尾；場次或節跨頁時下一頁重複標題
#[must_use]
pub fn pages(context: &Context, height: i32) -> Vec<Vec<Line<'_>>> {
    let mut pages: Vec<Vec<Line<'_>>> = Vec::new();
    let mut page = Vec::new();
    let mut used = 0;
    for (concert, found) in context.library.setlist.concerts.iter().enumerate() {
        let mut headed = false;
        let mut index = 0;
        for (part, section) in found.sections.iter().enumerate() {
            let title = match section.name.as_str() {
                "" if found.sections.len() > 1 => Some(format!("第 {} 節", part + 1)),
                "" => None,
                name => Some(name.to_owned()),
            };
            let mut parted = false;
            for piece in &section.books {
                let at = index;
                index += 1;
                let Some(book) = context.library.book(&piece.id) else { continue };
                let part_height = if title.is_some() { PART } else { 0 };
                let needed = ROW_HEIGHT + if headed { 0 } else { HEADING } + if parted { 0 } else { part_height };
                if used + needed > height && !page.is_empty() {
                    pages.push(mem::take(&mut page));
                    used = 0;
                    headed = false;
                    parted = false;
                }
                if !headed {
                    page.push(Line::Heading(&found.name));
                    used += HEADING;
                    headed = true;
                }
                if !parted {
                    if let Some(title) = &title {
                        page.push(Line::Part(title.clone()));
                        used += PART;
                    }
                    parted = true;
                }
                page.push(Line::Piece { concert, index: at, book });
                used += ROW_HEIGHT;
            }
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
        match line {
            Line::Heading(name) => {
                let (row, after) = remaining.split_top(HEADING);
                remaining = after;
                let text = row.inset_horizontal(PADDING);
                label(canvas, &context.font, name, text, (BODY_SIZE, BLACK, Align::Center));
                canvas.fill_rect(row.split_bottom(THIN).1.inset_horizontal(PADDING), BLACK);
            }
            Line::Part(name) => {
                let (row, after) = remaining.split_top(PART);
                remaining = after;
                label(canvas, &context.font, name, row.inset_horizontal(PADDING), (SMALL_SIZE, GRAY, Align::Left));
            }
            &Line::Piece { concert, index, book } => {
                let (row, after) = remaining.split_top(ROW_HEIGHT);
                remaining = after;
                let closing = !matches!(lines.get(position + 1), Some(Line::Piece { .. }));
                book_row(canvas, context, row, book, closing);
                targets.push((row, concert, index));
            }
        }
    }
    targets
}
