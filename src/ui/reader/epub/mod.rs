//! EPUB 的頁：依需要解析與排版並快取；位置記成「閱讀順序的第幾個檔、檔內字元」，換字級或轉向後重排仍停在同一段。
//! 排版以「段」為單位：一般 EPUB 一個檔一段；Zen 的文字 EPUB（`docs/epub.md`）一章的各個小檔接成一段，章內不換頁。

use std::collections::HashMap;
use std::ops::Range;

mod label;

use super::document::{Document, Entry};
use crate::app::Context;
use crate::base::geometry::Rect;
use crate::base::numeric::{f32_from_u64, f32_from_usize, floor, index, multiply_add};
use crate::data::library::Position;
use crate::document::epub::Epub;
use crate::document::epub::content::{Block, Content, parse};
use crate::document::layout::{Item, Page, Typography, page_of, paginate};
use crate::render::graphics::Canvas;
use crate::render::image;
use crate::render::text::draw_vertical;
use crate::ui::theme::{BLACK, GRAY};

/// 解碼後的圖片最多留幾張
const IMAGE_CACHE: usize = 6;

/// 排版結果適用的條件：版面與字級
#[derive(Debug, Clone, Copy, PartialEq)]
struct LayoutKey {
    frame: Rect,
    typography: Typography,
}

/// 一段連著排的內容：段裡各檔解析後接在一起，位置換成段內的字元位置
#[derive(Debug, Default)]
struct Joined {
    content: Content,
    /// 每個檔在段內從第幾個字元開始
    starts: Vec<u32>,
}

/// 段落等內容的位置往後移 `by`
const fn shifted(mut block: Block, by: u32) -> Block {
    match &mut block {
        Block::Text { start, .. } | Block::Image { start, .. } | Block::Rule { start } => {
            *start = start.saturating_add(by);
        }
    }
    block
}

#[derive(Debug)]
pub struct EpubDocument {
    epub: Epub,
    /// 每段第一個檔在閱讀順序裡的位置（`Epub::sections`）
    sections: Vec<usize>,
    /// 目前在第幾段
    section: usize,
    /// 段內第幾個字元：真正的位置，頁碼由它算出
    offset: u32,
    page: usize,
    page_count: usize,
    contents: HashMap<usize, Joined>,
    layouts: HashMap<usize, Vec<Page>>,
    key: Option<LayoutKey>,
    images: Vec<(String, Option<Canvas>)>,
    /// 每段之前所有段的份量（文字 EPUB 是字數，其他是位元組），算全書進度用
    before: Vec<u64>,
    total: u64,
}

/// 離段頭或段尾幾頁內，先排好相鄰的段
const PREPARE_WITHIN: usize = 2;

const fn typography(context: &Context) -> Typography {
    Typography {
        size: context.settings.font_size,
        line_height: context.settings.line_height,
        paragraph_spacing: context.settings.paragraph_spacing,
        vertical: context.settings.vertical,
    }
}

#[expect(clippy::multiple_inherent_impl, reason = "書籤清單的說明在 label.rs，這個檔才不會超過 400 行")]
impl EpubDocument {
    #[must_use]
    pub fn new(epub: Epub) -> Self {
        let sections = epub.sections();
        let mut before = Vec::with_capacity(sections.len());
        let mut total = 0;
        for section in 0..sections.len() {
            before.push(total);
            let range = section_range(&sections, section, epub.chapters.len());
            let weight: u64 = epub.chapters.get(range).map_or(0, |files| {
                files
                    .iter()
                    .map(|file| file.chars.map_or_else(|| u64::try_from(file.size).unwrap_or(0), u64::from))
                    .sum()
            });
            total += weight.max(1);
        }
        Self {
            epub,
            sections,
            section: 0,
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

    /// 閱讀順序裡第 `chapter` 個檔在第幾段
    fn section_of(&self, chapter: usize) -> usize {
        self.sections.partition_point(|start| *start <= chapter).saturating_sub(1)
    }

    fn joined(&mut self, section: usize) -> &Joined {
        let epub = &self.epub;
        let range = section_range(&self.sections, section, epub.chapters.len());
        self.contents.entry(section).or_insert_with(|| {
            let mut joined = Joined::default();
            for item in epub.chapters.get(range).unwrap_or_default() {
                let at = joined.content.length;
                let content =
                    epub.read_text(&item.path).ok().map_or_else(Content::default, |text| parse(&text, &item.path));
                joined.starts.push(at);
                joined.content.blocks.extend(content.blocks.into_iter().map(|block| shifted(block, at)));
                for (id, offset) in content.anchors {
                    joined.content.anchors.entry(id).or_insert_with(|| offset.saturating_add(at));
                }
                joined.content.length = at.saturating_add(content.length);
            }
            joined
        })
    }

    /// 閱讀順序的位置 → (段, 段內位置)；要讀那段的內容
    fn locate(&mut self, chapter: u32, offset: u32) -> (usize, u32) {
        let chapter = usize::try_from(chapter).unwrap_or(0).min(self.epub.chapters.len().saturating_sub(1));
        let section = self.section_of(chapter);
        let index = chapter - self.sections.get(section).copied().unwrap_or(0);
        let start = self.joined(section).starts.get(index).copied().unwrap_or(0);
        (section, start.saturating_add(offset))
    }

    /// 這段排好的頁（版面或字級變了就全部重排）
    fn pages(&mut self, section: usize, frame: Rect, context: &Context) -> &[Page] {
        let key = LayoutKey { frame, typography: typography(context) };
        if self.key != Some(key) {
            self.layouts.clear();
            self.key = Some(key);
        }
        if !self.layouts.contains_key(&section) {
            let blocks = self.joined(section).content.blocks.clone();
            let epub = &self.epub;
            let size_of = |path: &str| image::dimensions(&epub.read(path).ok()?);
            let pages = paginate(&blocks, &context.font, frame, key.typography, &size_of);
            self.layouts.insert(section, pages);
        }
        self.layouts.get(&section).map_or(&[], Vec::as_slice)
    }

    /// 依 `offset` 重算頁碼
    fn settle(&mut self, frame: Rect, context: &Context) {
        let offset = self.offset;
        let pages = self.pages(self.section, frame, context);
        let page = page_of(pages, offset);
        let count = pages.len().max(1);
        (self.page, self.page_count) = (page, count);
    }

    fn set_page(&mut self, section: usize, page: usize, frame: Rect, context: &Context) {
        let start = self.pages(section, frame, context).get(page).map_or(0, |found| found.start);
        self.section = section;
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

/// 第 `section` 段在閱讀順序裡的範圍
fn section_range(sections: &[usize], section: usize, chapters: usize) -> Range<usize> {
    let start = sections.get(section).copied().unwrap_or(chapters);
    start..sections.get(section + 1).copied().unwrap_or(chapters).max(start)
}

impl Document for EpubDocument {
    fn draw(&mut self, canvas: &mut Canvas, frame: Rect, context: &Context) {
        self.settle(frame, context);
        self.pages(self.section, frame, context);
        // 暫時拿出這段的頁，畫圖片時可以用快取（不複製整頁的字形）
        let Some(pages) = self.layouts.remove(&self.section) else { return };
        for item in pages.get(self.page).map_or(&[][..], |page| page.items.as_slice()) {
            match item {
                Item::Text { origin, size, glyphs } => context.font.draw(canvas, glyphs, *origin, *size, BLACK),
                Item::Column { origin, size, glyphs } => {
                    draw_vertical(&context.font, canvas, glyphs, *origin, *size, BLACK);
                }
                Item::Image { rect, path } => {
                    if let Some(picture) = self.image(path) {
                        canvas.draw_scaled(picture, *rect);
                    }
                }
                Item::Rule(rect) => canvas.fill_rect(*rect, GRAY),
            }
        }
        self.layouts.insert(self.section, pages);
    }

    /// 快到段尾時先排好下一段、在段首時先排好上一段；離目前超過一段的丟掉，記憶體不隨讀過的段數增加
    fn prepare(&mut self, frame: Rect, context: &Context, _targets: &[Position]) {
        let current = self.section;
        self.layouts.retain(|section, _| section.abs_diff(current) <= 1);
        self.contents.retain(|section, _| section.abs_diff(current) <= 1);
        if self.page + PREPARE_WITHIN >= self.page_count && current + 1 < self.sections.len() {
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
                self.set_page(self.section, self.page + 1, frame, context);
            } else if self.section + 1 < self.sections.len() {
                self.set_page(self.section + 1, 0, frame, context);
            } else {
                return false;
            }
        } else if self.page > 0 {
            self.set_page(self.section, self.page - 1, frame, context);
        } else if self.section > 0 {
            let previous = self.section - 1;
            let last = self.pages(previous, frame, context).len().saturating_sub(1);
            self.set_page(previous, last, frame, context);
        } else {
            return false;
        }
        true
    }

    /// 記成閱讀順序裡的檔與檔內位置（跟段怎麼分無關，舊的進度照樣對得上）
    fn position(&self) -> Position {
        let first = self.sections.get(self.section).copied().unwrap_or(0);
        let starts = self.contents.get(&self.section).map_or(&[][..], |joined| joined.starts.as_slice());
        let index = starts.partition_point(|start| *start <= self.offset).saturating_sub(1);
        let start = starts.get(index).copied().unwrap_or(0);
        Position::Text { chapter: u32::try_from(first + index).unwrap_or(0), offset: self.offset - start }
    }

    fn shows(&self, position: Position, frame: Rect, _context: &Context) -> bool {
        let Position::Text { chapter, offset } = position else { return false };
        let Ok(chapter) = usize::try_from(chapter) else { return false };
        let section = self.section_of(chapter);
        let index = chapter.saturating_sub(self.sections.get(section).copied().unwrap_or(0));
        let Some(start) = self.contents.get(&section).and_then(|joined| joined.starts.get(index)) else {
            return false;
        };
        self.key.is_some_and(|key| key.frame == frame)
            && section == self.section
            && self.layouts.get(&section).is_some_and(|pages| page_of(pages, start.saturating_add(offset)) == self.page)
    }

    fn go_to(&mut self, position: Position, frame: Rect, context: &Context) {
        if let Position::Text { chapter, offset } = position {
            (self.section, self.offset) = self.locate(chapter, offset);
            if !frame.is_empty() {
                self.settle(frame, context);
            }
        }
    }

    /// 文字 EPUB 照字數算（`zen:chars`），其他照檔案大小與段內頁數估
    fn fraction(&self) -> f32 {
        let before = self.before.get(self.section).copied().unwrap_or(0);
        let weight = self.before.get(self.section + 1).copied().unwrap_or(self.total).saturating_sub(before).max(1);
        let within = if self.epub.text {
            let length = self.contents.get(&self.section).map_or(1, |joined| joined.content.length.max(1));
            f32_from_u64(u64::from(self.offset)) / f32_from_u64(u64::from(length))
        } else {
            f32_from_usize(self.page + 1) / f32_from_usize(self.page_count.max(1))
        };
        multiply_add(f32_from_u64(weight), within.min(1.0), f32_from_u64(before)) / f32_from_u64(self.total.max(1))
    }

    /// `fraction` 的反向：先找段，再依段內的字數（文字 EPUB）或頁數換成頁，從那頁的開頭顯示
    fn go_to_fraction(&mut self, fraction: f32, frame: Rect, context: &Context) {
        let target = u64::try_from(floor(fraction.clamp(0.0, 1.0) * f32_from_u64(self.total))).unwrap_or(0);
        let section = self.before.partition_point(|before| *before <= target).saturating_sub(1);
        let section = section.min(self.sections.len().saturating_sub(1));
        let before = self.before.get(section).copied().unwrap_or(0);
        let weight = self.before.get(section + 1).copied().unwrap_or(self.total).saturating_sub(before).max(1);
        let within = (f32_from_u64(target.saturating_sub(before)) / f32_from_u64(weight)).clamp(0.0, 1.0);
        let page = if self.epub.text {
            let length = self.joined(section).content.length;
            let offset = u32::try_from(floor(within * f32_from_u64(u64::from(length)))).unwrap_or(0);
            page_of(self.pages(section, frame, context), offset)
        } else {
            let count = self.pages(section, frame, context).len().max(1);
            index(floor(within * f32_from_usize(count))).min(count - 1)
        };
        self.set_page(section, page, frame, context);
    }

    fn at_end(&self) -> bool {
        self.section + 1 >= self.sections.len() && self.page + 1 >= self.page_count
    }

    fn location(&self) -> String {
        format!("{}／{}", self.page + 1, self.page_count)
    }

    fn describe(&mut self, position: Position) -> String {
        self.label(position)
    }

    fn contents(&self) -> Vec<Entry> {
        self.epub.toc.iter().map(|entry| Entry { title: entry.title.clone(), depth: entry.depth }).collect()
    }

    fn current_entry(&self) -> Option<usize> {
        let joined = self.contents.get(&self.section);
        self.epub.toc.iter().rposition(|entry| {
            let Some(chapter) = self.epub.chapter_of(&entry.path) else { return false };
            let section = self.section_of(chapter);
            if section != self.section {
                return section < self.section;
            }
            let index = chapter - self.sections.get(section).copied().unwrap_or(0);
            let start = joined.and_then(|joined| joined.starts.get(index)).copied().unwrap_or(0);
            let anchored = entry.anchor.as_ref().and_then(|anchor| joined?.content.anchors.get(anchor)).copied();
            anchored.unwrap_or(start) <= self.offset
        })
    }

    fn go_to_entry(&mut self, entry: usize, frame: Rect, context: &Context) {
        let Some(target) = self.epub.toc.get(entry).cloned() else { return };
        let Some(chapter) = self.epub.chapter_of(&target.path) else { return };
        let (section, start) = self.locate(u32::try_from(chapter).unwrap_or(0), 0);
        let anchored = target.anchor.and_then(|anchor| self.joined(section).content.anchors.get(&anchor).copied());
        self.section = section;
        self.offset = anchored.unwrap_or(start);
        if !frame.is_empty() {
            self.settle(frame, context);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::data::paths::Paths;
    use crate::document::epub::sample;
    use crate::document::zip::Archive;
    use crate::render::text::Font;

    #[test]
    fn neighbouring_chapters_are_laid_out_ahead_and_far_ones_dropped() {
        let folder = tempfile::tempdir().unwrap();
        let font = Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
        let context = Context::load(Paths::under(folder.path()), font, 0);
        let chapters = [("一.xhtml", "<p>甲</p>"), ("二.xhtml", "<p>乙</p>"), ("三.xhtml", "<p>丙</p>")];
        let epub = Epub::from_archive(Archive::from_bytes(sample("書", &chapters)).unwrap()).unwrap();
        let mut document = EpubDocument::new(epub);
        let frame = Rect::new(80, 80, 1360, 1800);
        document.go_to(Position::Text { chapter: 0, offset: 0 }, frame, &context);
        assert!(!document.layouts.contains_key(&1));
        document.prepare(frame, &context, &[]);
        assert!(document.layouts.contains_key(&1), "一頁的章：下一章先排好");
        document.go_to(Position::Text { chapter: 2, offset: 0 }, frame, &context);
        document.prepare(frame, &context, &[]);
        let mut kept: Vec<usize> = document.layouts.keys().copied().collect();
        kept.sort_unstable();
        assert_eq!(kept, [1, 2], "第一章離太遠，丟掉");
    }

    /// Zen 文字 EPUB：第一章切成兩個小檔，第二章一個（`docs/epub.md`）
    fn text_epub() -> Epub {
        use crate::document::zip::build;
        let page = |body: &str| format!("<html><body>{body}</body></html>");
        let opf = r##"<package><metadata><dc:title>書</dc:title>
            <meta property="zen:profile">text 1</meta><meta property="zen:chars">13</meta>
            <meta refines="#a1" property="zen:chars">5</meta><meta refines="#a2" property="zen:chars">2</meta>
            <meta refines="#b1" property="zen:chars">6</meta></metadata>
            <manifest><item id="nav" href="nav.xhtml" properties="nav" media-type="application/xhtml+xml"/>
            <item id="a1" href="a1.xhtml" media-type="application/xhtml+xml"/>
            <item id="a2" href="a2.xhtml" media-type="application/xhtml+xml"/>
            <item id="b1" href="b1.xhtml" media-type="application/xhtml+xml"/></manifest>
            <spine><itemref idref="a1"/><itemref idref="a2"/><itemref idref="b1"/></spine></package>"##;
        let nav = r#"<nav epub:type="toc"><ol><li><a href="a1.xhtml">一</a></li><li><a href="b1.xhtml">二</a></li></ol></nav>"#;
        let files: Vec<(String, Vec<u8>)> = vec![
            ("mimetype".to_owned(), b"application/epub+zip".to_vec()),
            (
                "META-INF/container.xml".to_owned(),
                br#"<container><rootfiles><rootfile full-path="content.opf"/></rootfiles></container>"#.to_vec(),
            ),
            ("content.opf".to_owned(), opf.as_bytes().to_vec()),
            ("nav.xhtml".to_owned(), page(nav).into_bytes()),
            ("a1.xhtml".to_owned(), page("<h1>一</h1><p>甲乙</p>").into_bytes()),
            ("a2.xhtml".to_owned(), page("<p>丙</p>").into_bytes()),
            ("b1.xhtml".to_owned(), page("<h1>二</h1><p>丁戊己</p>").into_bytes()),
        ];
        let borrowed: Vec<(&str, &[u8])> =
            files.iter().map(|(name, bytes)| (name.as_str(), bytes.as_slice())).collect();
        Epub::from_archive(Archive::from_bytes(build(&borrowed)).unwrap()).unwrap()
    }

    #[test]
    fn small_files_of_one_chapter_are_laid_out_together() {
        let folder = tempfile::tempdir().unwrap();
        let font = Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
        let context = Context::load(Paths::under(folder.path()), font, 0);
        let epub = text_epub();
        assert!(epub.text);
        assert_eq!(epub.sections(), [0, 2], "第二個小檔接著第一個");
        let mut document = EpubDocument::new(epub);
        let frame = Rect::new(80, 80, 1360, 1800);
        // 第二個小檔的開頭（「丙」）：在第一段、段內第 5 個字（「一」1+1、「甲乙」2+1）
        document.go_to(Position::Text { chapter: 1, offset: 0 }, frame, &context);
        assert_eq!((document.section, document.offset, document.page_count), (0, 5, 1), "同一章排在同一頁");
        assert_eq!(document.position(), Position::Text { chapter: 1, offset: 0 }, "記回去還是檔與檔內位置");
        assert!(document.shows(Position::Text { chapter: 0, offset: 0 }, frame, &context));
        assert!((document.fraction() - 5.0 / 13.0).abs() < 0.01, "照字數算：{}", document.fraction());
        assert_eq!(document.current_entry(), Some(0));
        assert!(document.turn(true, frame, &context));
        assert_eq!(document.position(), Position::Text { chapter: 2, offset: 0 }, "下一頁是第二章");
        assert_eq!(document.current_entry(), Some(1));
        document.go_to_entry(0, frame, &context);
        assert_eq!(document.position(), Position::Text { chapter: 0, offset: 0 });
    }
}
