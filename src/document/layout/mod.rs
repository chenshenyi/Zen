//! 排版：段落斷行後依頁高分頁。每頁記下第一個字的位置，換字級後用它找回同一頁。
//! 行距分兩種：自動換行用行高；換行符（段落結尾、`<br>`）之後另外加段距，頁首不加。

pub mod lines;

use std::mem;

use crate::base::geometry::{Point, Rect};
use crate::base::numeric::{f32_from_i32, multiply_add, quotient, round};
use crate::document::epub::content::{Block, Style};
use crate::render::text::{Font, Placed};
use lines::{break_lines, is_cjk};

/// 標題各層級的字級倍數（索引 0 是內文）
const HEADING_SCALE: [f32; 7] = [1.0, 1.5, 1.35, 1.2, 1.1, 1.05, 1.0];
/// 標題的行高倍數（比內文緊）
const HEADING_LINE_HEIGHT: f32 = 1.3;
/// 圖片最多放大幾倍（書裡的圖多半是 96 DPI 做的，螢幕是 300 DPI）
const IMAGE_MAX_SCALE: f32 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Typography {
    /// 內文字級（像素）
    pub size: f32,
    /// 行高（字級的倍數）：同一段自動換行的行與行
    pub line_height: f32,
    /// 段距（字級的倍數）：換行符之後、下一行之前多空的距離
    pub paragraph_spacing: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// 一行字：基線起點、字級、字形
    Text {
        origin: Point,
        size: f32,
        glyphs: Vec<Placed>,
    },
    Image {
        rect: Rect,
        path: String,
    },
    Rule(Rect),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Page {
    pub items: Vec<Item>,
    /// 這頁第一個字（或圖）在章裡的位置
    pub start: u32,
}

/// 位置 `offset` 在哪一頁
#[must_use]
pub fn page_of(pages: &[Page], offset: u32) -> usize {
    pages.partition_point(|page| page.start <= offset).saturating_sub(1)
}

struct Paginator<'a> {
    font: &'a Font,
    frame: Rect,
    typography: Typography,
    pages: Vec<Page>,
    page: Page,
    started: bool,
    y: i32,
    /// 上一段結束、下一行之前要加的段距（到了頁首就不加）
    gap: i32,
}

impl Paginator<'_> {
    fn paragraph_gap(&self) -> i32 {
        round(self.typography.size * self.typography.paragraph_spacing)
    }

    fn body_line(&self) -> i32 {
        round(self.typography.size * self.typography.line_height)
    }

    const fn remaining(&self) -> i32 {
        self.frame.bottom - self.y
    }

    fn new_page(&mut self) {
        if !self.page.items.is_empty() {
            self.pages.push(mem::take(&mut self.page));
        }
        self.started = false;
        self.y = self.frame.top;
        self.gap = 0;
    }

    const fn mark(&mut self, offset: u32) {
        if !self.started {
            self.page.start = offset;
            self.started = true;
        }
    }

    fn text(&mut self, style: Style, text: &str, start: u32) {
        let level = usize::from(style.heading.min(6));
        let size = self.typography.size * HEADING_SCALE.get(level).copied().unwrap_or(1.0);
        let heading = style.heading > 0;
        let line_box = if heading { round(size * HEADING_LINE_HEIGHT) } else { self.body_line() };
        let inset = round(self.typography.size * 2.0 * f32::from(style.quote));
        let width = f32_from_i32(self.frame.width() - inset * 2);
        let indent_first = !heading
            && !style.center
            && !style.preformatted
            && text.chars().next().is_some_and(|first| is_cjk(first) && first != '　');
        if heading {
            // 標題前後有自己的空白，不再加段距
            self.gap = 0;
        }
        if heading && self.y > self.frame.top {
            // 標題前空一行；剩下的空間放不下標題加兩行內文就換頁
            self.y += self.body_line();
            if self.remaining() < line_box * 2 + self.body_line() * 2 {
                self.new_page();
            }
        }
        let metrics = self.font.metrics(size);
        let baseline_offset =
            round(multiply_add(f32_from_i32(line_box) - metrics.ascent - metrics.descent, 0.5, metrics.ascent));
        let mut offset = start;
        for (index, segment) in text.split('\n').enumerate() {
            let indent = if indent_first && index == 0 { size * 2.0 } else { 0.0 };
            for (line_number, line) in break_lines(self.font, segment, size, width, indent).into_iter().enumerate() {
                if self.y > self.frame.top {
                    self.y += mem::take(&mut self.gap);
                }
                if self.y + line_box > self.frame.bottom {
                    self.new_page();
                }
                self.mark(offset + line.start);
                let left = self.frame.left + inset;
                let x = if style.center {
                    left + quotient(round(width - line.width), 2)
                } else if line_number == 0 {
                    left + round(indent)
                } else {
                    left
                };
                self.page.items.push(Item::Text {
                    origin: Point::new(x, self.y + baseline_offset),
                    size,
                    glyphs: line.glyphs,
                });
                self.y += line_box;
            }
            offset += u32::try_from(segment.chars().count()).unwrap_or(0) + 1;
            // 換行符之後加段距（程式碼之類保留原樣的文字不加）
            if !heading && !style.preformatted {
                self.gap = self.paragraph_gap();
            }
        }
        if heading {
            self.y += quotient(self.body_line(), 2);
        }
    }

    fn image(&mut self, path: &str, start: u32, (width, height): (u32, u32)) {
        let (width, height) =
            (f32::from(u16::try_from(width).unwrap_or(u16::MAX)), f32::from(u16::try_from(height).unwrap_or(u16::MAX)));
        if width < 1.0 || height < 1.0 {
            return;
        }
        self.gap = 0;
        if self.started {
            self.y += quotient(self.body_line(), 3);
        }
        let fit = |space: i32, size: f32| f32_from_i32(space) / size;
        let full = fit(self.frame.width(), width).min(fit(self.frame.height(), height)).min(IMAGE_MAX_SCALE);
        let scaled_height = round(height * full);
        if scaled_height > self.remaining() && self.started {
            self.new_page();
        }
        let scale = full.min(fit(self.remaining(), height));
        let (shown_width, shown_height) = (round(width * scale), round(height * scale));
        let left = self.frame.left + quotient(self.frame.width() - shown_width, 2);
        self.mark(start);
        self.page
            .items
            .push(Item::Image { rect: Rect::sized(left, self.y, shown_width, shown_height), path: path.to_owned() });
        self.y += shown_height + quotient(self.body_line(), 3);
    }

    fn rule(&mut self, start: u32) {
        self.gap = 0;
        if self.remaining() < self.body_line() {
            self.new_page();
        }
        self.mark(start);
        let width = quotient(self.frame.width(), 3);
        let middle = self.y + quotient(self.body_line(), 2);
        let left = self.frame.left + width;
        self.page.items.push(Item::Rule(Rect::new(left, middle - 1, left + width, middle + 2)));
        self.y += self.body_line();
    }
}

/// 把一章排成頁；`image_size` 回傳圖片的原始寬高（讀不到時略過那張圖）
#[must_use]
pub fn paginate(
    blocks: &[Block],
    font: &Font,
    frame: Rect,
    typography: Typography,
    image_size: &dyn Fn(&str) -> Option<(u32, u32)>,
) -> Vec<Page> {
    let mut paginator = Paginator {
        font,
        frame,
        typography,
        pages: Vec::new(),
        page: Page::default(),
        started: false,
        y: frame.top,
        gap: 0,
    };
    for block in blocks {
        match block {
            Block::Text { style, text, start } => paginator.text(*style, text, *start),
            Block::Image { path, start } => {
                if let Some(size) = image_size(path) {
                    paginator.image(path, *start, size);
                }
            }
            Block::Rule { start } => paginator.rule(*start),
        }
    }
    paginator.new_page();
    if paginator.pages.is_empty() {
        paginator.pages.push(Page::default());
    }
    paginator.pages
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::LazyLock;

    use super::*;
    use crate::document::epub::content::parse;

    static FONT: LazyLock<Font> = LazyLock::new(|| Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap());
    const TYPOGRAPHY: Typography = Typography { size: 40.0, line_height: 1.5, paragraph_spacing: 0.0 };

    fn pages_of(source: &str, frame: Rect) -> Vec<Page> {
        paginate(&parse(source, "a.xhtml").blocks, &FONT, frame, TYPOGRAPHY, &|_| Some((100, 50)))
    }

    fn line_tops(source: &str, typography: Typography) -> Vec<i32> {
        let pages =
            paginate(&parse(source, "a.xhtml").blocks, &FONT, Rect::new(0, 0, 400, 2000), typography, &|_| None);
        pages[0]
            .items
            .iter()
            .filter_map(|item| if let Item::Text { origin, .. } = item { Some(origin.y) } else { None })
            .collect()
    }

    #[test]
    fn paragraph_spacing_only_follows_line_breaks() {
        // 第一段會自動換成兩行；第二段用 <br> 分成兩行
        let source = format!("<p>{}</p><p>甲<br/>乙</p>", "天地玄黃宇宙洪荒天地玄黃宇宙洪荒");
        let spaced = Typography { paragraph_spacing: 0.5, ..TYPOGRAPHY };
        let tight = line_tops(&source, TYPOGRAPHY);
        let loose = line_tops(&source, spaced);
        let steps = |tops: &[i32]| tops.windows(2).map(|pair| pair[1] - pair[0]).collect::<Vec<_>>();
        assert_eq!(steps(&tight), [60, 60, 60], "沒有段距時都是行高");
        assert_eq!(steps(&loose), [60, 80, 80], "自動換行只有行高；段落之間、<br> 之後多 20（0.5 × 40）");
        assert_eq!(tight[0], loose[0], "頁首不加段距");
    }

    #[test]
    fn long_chapters_split_into_pages_that_find_their_offsets() {
        let paragraph = format!("<p>{}</p>", "天地玄黃宇宙洪荒".repeat(20));
        let pages = pages_of(&paragraph.repeat(6), Rect::new(0, 0, 400, 600));
        assert!(pages.len() > 5, "{} 頁", pages.len());
        assert!(pages.windows(2).all(|pair| pair[0].start < pair[1].start), "每頁的起點遞增");
        let third = pages[3].start;
        assert_eq!(page_of(&pages, third), 3);
        assert_eq!(page_of(&pages, third + 1), 3);
        assert_eq!(page_of(&pages, 0), 0);
        let lines_per_page = pages[1].items.len();
        assert_eq!(lines_per_page, 10, "600 高、行高 60");
    }

    #[test]
    fn chinese_paragraphs_indent_two_characters_and_headings_center() {
        let pages = pages_of(
            "<h2 style=\"text-align:center\">章名</h2><p>內文開始</p><p>Latin text</p>",
            Rect::new(0, 0, 800, 1000),
        );
        let origins: Vec<Point> = pages[0]
            .items
            .iter()
            .filter_map(|item| if let Item::Text { origin, .. } = item { Some(*origin) } else { None })
            .collect();
        assert!(origins[0].x > 250, "置中的標題：{:?}", origins[0]);
        assert_eq!(origins[1].x, 80, "中文段落縮兩字");
        assert_eq!(origins[2].x, 0, "西文段落不縮");
    }

    #[test]
    fn images_scale_to_the_page_and_empty_chapters_still_have_a_page() {
        let pages = pages_of("<p>字</p><img src=\"x.png\"/>", Rect::new(0, 0, 600, 800));
        let image =
            pages[0].items.iter().find_map(|item| if let Item::Image { rect, .. } = item { Some(*rect) } else { None });
        assert_eq!(image.map(Rect::width), Some(300), "100 寬放大到最多 3 倍");
        assert_eq!(pages_of("", Rect::new(0, 0, 600, 800)).len(), 1);
    }
}
