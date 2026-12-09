//! 排版：段落斷行後依頁高分頁。每頁記下第一個字的位置，換字級後用它找回同一頁。
//! 行距分兩種：自動換行用行高；換行符（段落結尾、`<br>`）之後另外加段距，頁首不加。
//! 直排時同一套規則轉個方向：行變成由上往下的欄，欄由右往左排；圖片照原樣直立，依寬度佔欄的位置。

pub mod lines;

use std::mem;

use crate::base::geometry::{Point, Rect};
use crate::base::numeric::{f32_from_i32, multiply_add, quotient, round};
use crate::document::epub::content::{Block, Style};
use crate::render::text::{Font, Placed, shape_vertical};
use lines::{break_lines, break_placed, is_cjk};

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
    /// 直排：由上往下、由右往左
    pub vertical: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// 一行字：基線起點、字級、字形
    Text {
        origin: Point,
        size: f32,
        glyphs: Vec<Placed>,
    },
    /// 直排的一欄字：欄中線的頂端、字級、字形（`x` 是往下的位置）
    Column {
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

/// 分頁的狀態。位置都沿著兩個方向算：「行內」是一行字前進的方向（橫排往右、直排往下），
/// 「行間」是行與行前進的方向（橫排往下、直排往左）；`y` 是這頁已經用掉的行間長度。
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

    /// 一行的長度
    const fn inline_length(&self) -> i32 {
        if self.typography.vertical { self.frame.height() } else { self.frame.width() }
    }

    /// 一頁能放的行間長度
    const fn block_length(&self) -> i32 {
        if self.typography.vertical { self.frame.width() } else { self.frame.height() }
    }

    const fn remaining(&self) -> i32 {
        self.block_length() - self.y
    }

    /// 行間位置 `block`、行內位置 `inline` 開始的一塊（行間長 `across`、行內長 `along`）在螢幕上的範圍
    const fn place(&self, (block, across): (i32, i32), (inline, along): (i32, i32)) -> Rect {
        if self.typography.vertical {
            Rect::sized(self.frame.right - block - across, self.frame.top + inline, across, along)
        } else {
            Rect::sized(self.frame.left + inline, self.frame.top + block, along, across)
        }
    }

    fn new_page(&mut self) {
        if !self.page.items.is_empty() {
            self.pages.push(mem::take(&mut self.page));
        }
        self.started = false;
        self.y = 0;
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
        let width = f32_from_i32(self.inline_length() - inset * 2);
        let indent_first = !heading
            && !style.center
            && !style.preformatted
            && text.chars().next().is_some_and(|first| is_cjk(first) && first != '　');
        if heading {
            // 標題前後有自己的空白，不再加段距
            self.gap = 0;
        }
        if heading && self.y > 0 {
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
            let lines = if self.typography.vertical {
                break_placed(segment, &shape_vertical(self.font, segment, size), width, indent)
            } else {
                break_lines(self.font, segment, size, width, indent)
            };
            for (line_number, line) in lines.into_iter().enumerate() {
                if self.y > 0 {
                    self.y += mem::take(&mut self.gap);
                }
                if self.y + line_box > self.block_length() {
                    self.new_page();
                }
                self.mark(offset + line.start);
                let inline = if style.center {
                    inset + quotient(round(width - line.width), 2)
                } else if line_number == 0 {
                    inset + round(indent)
                } else {
                    inset
                };
                self.push_line(line.glyphs, size, inline, (line_box, baseline_offset));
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

    /// 放一行字：行內位置 `inline`；行高 `line_box`，橫排的基線在行頂往下 `baseline_offset`，直排的字排在欄的中線
    fn push_line(&mut self, glyphs: Vec<Placed>, size: f32, inline: i32, (line_box, baseline_offset): (i32, i32)) {
        let area = self.place((self.y, line_box), (inline, 0));
        self.page.items.push(if self.typography.vertical {
            Item::Column { origin: Point::new(area.left + quotient(line_box, 2), area.top), size, glyphs }
        } else {
            Item::Text { origin: Point::new(area.left, area.top + baseline_offset), size, glyphs }
        });
        self.y += line_box;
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
        // 圖片不轉向：行間方向佔的是橫排的高、直排的寬
        let (across, along) = if self.typography.vertical { (width, height) } else { (height, width) };
        let fit = |space: i32, size: f32| f32_from_i32(space) / size;
        let full = fit(self.inline_length(), along).min(fit(self.block_length(), across)).min(IMAGE_MAX_SCALE);
        if round(across * full) > self.remaining() && self.started {
            self.new_page();
        }
        let scale = full.min(fit(self.remaining(), across));
        let (shown_across, shown_along) = (round(across * scale), round(along * scale));
        self.mark(start);
        let inline = quotient(self.inline_length() - shown_along, 2);
        let rect = self.place((self.y, shown_across), (inline, shown_along));
        self.page.items.push(Item::Image { rect, path: path.to_owned() });
        self.y += shown_across + quotient(self.body_line(), 3);
    }

    fn rule(&mut self, start: u32) {
        self.gap = 0;
        if self.remaining() < self.body_line() {
            self.new_page();
        }
        self.mark(start);
        let length = quotient(self.inline_length(), 3);
        let middle = self.y + quotient(self.body_line(), 2);
        self.page.items.push(Item::Rule(self.place((middle - 1, 3), (length, length))));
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
    let mut paginator =
        Paginator { font, frame, typography, pages: Vec::new(), page: Page::default(), started: false, y: 0, gap: 0 };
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
mod tests;
