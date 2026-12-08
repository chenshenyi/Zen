//! EPUB 的頁：章節依需要解析與排版並快取；位置記成「章、章內字元」，換字級或轉向後重排仍停在同一段。

use std::collections::HashMap;

use super::document::{Document, Entry};
use crate::app::Context;
use crate::base::geometry::Rect;
use crate::base::numeric::{f32_from_usize, multiply_add};
use crate::data::library::Position;
use crate::document::epub::Epub;
use crate::document::epub::content::{Content, parse};
use crate::document::layout::{Item, Page, Typography, page_of, paginate};
use crate::render::graphics::Canvas;
use crate::render::image;
use crate::ui::theme::{BLACK, GRAY};

/// 解碼後的圖片最多留幾張
const IMAGE_CACHE: usize = 6;

/// 排版結果適用的條件：版面與字級
#[derive(Debug, Clone, Copy, PartialEq)]
struct LayoutKey {
    frame: Rect,
    typography: Typography,
}

#[derive(Debug)]
pub struct EpubDocument {
    epub: Epub,
    chapter: usize,
    /// 章內第幾個字元：真正的位置，頁碼由它算出
    offset: u32,
    page: usize,
    page_count: usize,
    contents: HashMap<usize, Content>,
    layouts: HashMap<usize, Vec<Page>>,
    key: Option<LayoutKey>,
    images: Vec<(String, Option<Canvas>)>,
    /// 每章之前所有章的大小總和，算全書進度用
    before: Vec<usize>,
    total: usize,
}

/// 離章頭或章尾幾頁內，先排好相鄰的章
const PREPARE_WITHIN: usize = 2;

const fn typography(context: &Context) -> Typography {
    Typography { size: context.settings.font_size, line_height: context.settings.line_height }
}

impl EpubDocument {
    #[must_use]
    pub fn new(epub: Epub) -> Self {
        let mut before = Vec::with_capacity(epub.chapters.len());
        let mut total = 0;
        for chapter in &epub.chapters {
            before.push(total);
            total += chapter.size.max(1);
        }
        Self {
            epub,
            chapter: 0,
            offset: 0,
            page: 0,
            page_count: 1,
            contents: HashMap::new(),
            layouts: HashMap::new(),
            key: None,
            images: Vec::new(),
            before,
            total,
        }
    }

    fn content(&mut self, chapter: usize) -> &Content {
        let epub = &self.epub;
        self.contents.entry(chapter).or_insert_with(|| {
            epub.chapters
                .get(chapter)
                .and_then(|item| Some(parse(&epub.read_text(&item.path).ok()?, &item.path)))
                .unwrap_or_default()
        })
    }

    /// 這章排好的頁（版面或字級變了就全部重排）
    fn pages(&mut self, chapter: usize, frame: Rect, context: &Context) -> &[Page] {
        let key = LayoutKey { frame, typography: typography(context) };
        if self.key != Some(key) {
            self.layouts.clear();
            self.key = Some(key);
        }
        if !self.layouts.contains_key(&chapter) {
            let blocks = self.content(chapter).blocks.clone();
            let epub = &self.epub;
            let size_of = |path: &str| image::dimensions(&epub.read(path).ok()?);
            let pages = paginate(&blocks, &context.font, frame, key.typography, &size_of);
            self.layouts.insert(chapter, pages);
        }
        self.layouts.get(&chapter).map_or(&[], Vec::as_slice)
    }

    /// 依 `offset` 重算頁碼
    fn settle(&mut self, frame: Rect, context: &Context) {
        let offset = self.offset;
        let pages = self.pages(self.chapter, frame, context);
        let page = page_of(pages, offset);
        let count = pages.len().max(1);
        (self.page, self.page_count) = (page, count);
    }

    fn set_page(&mut self, chapter: usize, page: usize, frame: Rect, context: &Context) {
        let start = self.pages(chapter, frame, context).get(page).map_or(0, |found| found.start);
        self.chapter = chapter;
        self.offset = start;
        self.settle(frame, context);
    }

    fn image(&mut self, path: &str) -> Option<&Canvas> {
        if let Some(found) = self.images.iter().position(|(cached, _)| cached == path) {
            let entry = self.images.remove(found);
            self.images.push(entry);
        } else {
            let decoded = self.epub.read(path).ok().and_then(|bytes| image::decode(&bytes));
            if self.images.len() >= IMAGE_CACHE {
                self.images.remove(0);
            }
            self.images.push((path.to_owned(), decoded));
        }
        self.images.last().and_then(|(_, canvas)| canvas.as_ref())
    }
}

impl Document for EpubDocument {
    fn draw(&mut self, canvas: &mut Canvas, frame: Rect, context: &Context) {
        self.settle(frame, context);
        self.pages(self.chapter, frame, context);
        // 暫時拿出這章的頁，畫圖片時可以用快取（不複製整頁的字形）
        let Some(pages) = self.layouts.remove(&self.chapter) else { return };
        for item in pages.get(self.page).map_or(&[][..], |page| page.items.as_slice()) {
            match item {
                Item::Text { origin, size, glyphs } => context.font.draw(canvas, glyphs, *origin, *size, BLACK),
                Item::Image { rect, path } => {
                    if let Some(picture) = self.image(path) {
                        canvas.draw_scaled(picture, *rect);
                    }
                }
                Item::Rule(rect) => canvas.fill_rect(*rect, GRAY),
            }
        }
        self.layouts.insert(self.chapter, pages);
    }

    /// 快到章尾時先排好下一章、在章首時先排好上一章；離目前超過一章的排版丟掉，記憶體不隨讀過的章數增加
    fn prepare(&mut self, frame: Rect, context: &Context) {
        let current = self.chapter;
        self.layouts.retain(|chapter, _| chapter.abs_diff(current) <= 1);
        self.contents.retain(|chapter, _| chapter.abs_diff(current) <= 1);
        if self.page + PREPARE_WITHIN >= self.page_count && current + 1 < self.epub.chapters.len() {
            let _next: &[Page] = self.pages(current + 1, frame, context);
        }
        if self.page < PREPARE_WITHIN && current > 0 {
            let _previous: &[Page] = self.pages(current - 1, frame, context);
        }
    }

    fn turn(&mut self, forward: bool, frame: Rect, context: &Context) -> bool {
        self.settle(frame, context);
        if forward {
            if self.page + 1 < self.page_count {
                self.set_page(self.chapter, self.page + 1, frame, context);
            } else if self.chapter + 1 < self.epub.chapters.len() {
                self.set_page(self.chapter + 1, 0, frame, context);
            } else {
                return false;
            }
        } else if self.page > 0 {
            self.set_page(self.chapter, self.page - 1, frame, context);
        } else if self.chapter > 0 {
            let previous = self.chapter - 1;
            let last = self.pages(previous, frame, context).len().saturating_sub(1);
            self.set_page(previous, last, frame, context);
        } else {
            return false;
        }
        true
    }

    fn position(&self) -> Position {
        Position::Text { chapter: u32::try_from(self.chapter).unwrap_or(0), offset: self.offset }
    }

    fn shows(&self, position: Position, frame: Rect, _context: &Context) -> bool {
        let Position::Text { chapter, offset } = position else { return false };
        let same_key = self.key.is_some_and(|key| key.frame == frame);
        same_key
            && usize::try_from(chapter).ok() == Some(self.chapter)
            && self.layouts.get(&self.chapter).is_some_and(|pages| page_of(pages, offset) == self.page)
    }

    fn go_to(&mut self, position: Position, frame: Rect, context: &Context) {
        if let Position::Text { chapter, offset } = position {
            self.chapter = usize::try_from(chapter).unwrap_or(0).min(self.epub.chapters.len().saturating_sub(1));
            self.offset = offset;
            if !frame.is_empty() {
                self.settle(frame, context);
            }
        }
    }

    fn fraction(&self) -> f32 {
        let size = self.epub.chapters.get(self.chapter).map_or(1, |chapter| chapter.size.max(1));
        let within = f32_from_usize(self.page + 1) / f32_from_usize(self.page_count.max(1));
        let before = f32_from_usize(self.before.get(self.chapter).copied().unwrap_or(0));
        multiply_add(f32_from_usize(size), within, before) / f32_from_usize(self.total.max(1))
    }

    fn at_end(&self) -> bool {
        self.chapter + 1 >= self.epub.chapters.len() && self.page + 1 >= self.page_count
    }

    fn location(&self) -> String {
        format!("{}／{}", self.page + 1, self.page_count)
    }

    fn contents(&self) -> Vec<Entry> {
        self.epub.toc.iter().map(|entry| Entry { title: entry.title.clone(), depth: entry.depth }).collect()
    }

    fn current_entry(&self) -> Option<usize> {
        let anchors = self.contents.get(&self.chapter).map(|content| &content.anchors);
        self.epub.toc.iter().rposition(|entry| match self.epub.chapter_of(&entry.path) {
            Some(chapter) if chapter < self.chapter => true,
            Some(chapter) if chapter == self.chapter => entry.anchor.as_ref().is_none_or(|anchor| {
                anchors.and_then(|anchors| anchors.get(anchor)).is_none_or(|at| *at <= self.offset)
            }),
            _ => false,
        })
    }

    fn go_to_entry(&mut self, entry: usize, frame: Rect, context: &Context) {
        let Some(target) = self.epub.toc.get(entry).cloned() else { return };
        let Some(chapter) = self.epub.chapter_of(&target.path) else { return };
        let offset = target.anchor.and_then(|anchor| self.content(chapter).anchors.get(&anchor).copied()).unwrap_or(0);
        self.go_to(Position::Text { chapter: u32::try_from(chapter).unwrap_or(0), offset }, frame, context);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::data::settings::Settings;
    use crate::document::epub::sample;
    use crate::document::zip::Archive;
    use crate::render::text::Font;

    #[test]
    fn neighbouring_chapters_are_laid_out_ahead_and_far_ones_dropped() {
        let folder = tempfile::tempdir().unwrap();
        Settings { library: folder.path().to_path_buf(), ..Settings::default() }.save(folder.path()).unwrap();
        let font = Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
        let context = Context::load(folder.path().to_path_buf(), font, 0);
        let chapters = [("一.xhtml", "<p>甲</p>"), ("二.xhtml", "<p>乙</p>"), ("三.xhtml", "<p>丙</p>")];
        let epub = Epub::from_archive(Archive::from_bytes(sample("書", &chapters)).unwrap()).unwrap();
        let mut document = EpubDocument::new(epub);
        let frame = Rect::new(80, 80, 1360, 1800);
        document.go_to(Position::Text { chapter: 0, offset: 0 }, frame, &context);
        assert!(!document.layouts.contains_key(&1));
        document.prepare(frame, &context);
        assert!(document.layouts.contains_key(&1), "一頁的章：下一章先排好");
        document.go_to(Position::Text { chapter: 2, offset: 0 }, frame, &context);
        document.prepare(frame, &context);
        let mut kept: Vec<usize> = document.layouts.keys().copied().collect();
        kept.sort_unstable();
        assert_eq!(kept, [1, 2], "第一章離太遠，丟掉");
    }
}
