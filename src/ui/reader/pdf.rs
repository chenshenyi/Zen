//! PDF 的頁：整頁畫成圖後快取最近幾頁。畫面送出後在背景先畫下一頁、這頁跳轉標記要去的頁、上一頁，翻頁或跳轉時直接拿來用。
//! 手寫筆的筆畫以頁面比例存，直接畫在畫布上並只更新那一小塊（黑白快速模式），抬筆後存檔。

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use hayro::hayro_syntax::Pdf;

use super::document::{Document, Entry, Inked, Pen};
use crate::app::Context;
use crate::base::geometry::{Point, Rect};
use crate::base::numeric::{ceil, f32_from_i32, f32_from_usize, index, multiply_add, quotient, signed};
use crate::data::ink::{Ink, Stroke};
use crate::data::library::Position;
use crate::document::pdf::PdfFile;
use crate::document::pdf::outline::{OutlineEntry, outline};
use crate::document::pdf::prefetch::Prefetcher;
use crate::input::Phase;
use crate::render::graphics::Canvas;
use crate::render::graphics::stroke::segment;
use crate::ui::theme::BLACK;

/// 快取幾頁（目前、下一頁、上一頁、跳轉標記要去的頁）
const CACHE: usize = 6;
/// 橡皮擦的半徑（像素）
const ERASER: f32 = 24.0;

type Bounds = (i32, i32);

pub struct PdfDocument {
    file: PdfFile,
    pdf: Pdf,
    id: String,
    data: PathBuf,
    page: usize,
    count: usize,
    cache: Vec<(usize, Bounds, Arc<Canvas>)>,
    prefetcher: Prefetcher,
    /// 目前這頁畫在螢幕上的位置
    placed: Rect,
    ink: Ink,
    /// 筆跡改過、還沒寫檔
    ink_unsaved: bool,
    /// 正在寫的一筆：筆畫、上一個點、到目前畫過的範圍
    stroke: Option<(Stroke, Point, Rect)>,
    /// 大綱（目錄）
    outline: Vec<OutlineEntry>,
}

impl fmt::Debug for PdfDocument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PdfDocument")
            .field("id", &self.id)
            .field("page", &self.page)
            .field("count", &self.count)
            .finish_non_exhaustive()
    }
}

impl PdfDocument {
    /// # Errors
    /// 打不開 PDF 時回傳原因
    pub fn open(file: PdfFile, id: &str, context: &Context) -> Result<Self, String> {
        let pdf = file.document()?;
        let count = pdf.pages().len();
        if count == 0 {
            return Err("這個 PDF 沒有頁面".to_owned());
        }
        let outline = outline(&pdf);
        Ok(Self {
            prefetcher: Prefetcher::start(file.clone()),
            file,
            pdf,
            id: id.to_owned(),
            data: context.paths.data.clone(),
            page: 0,
            count,
            cache: Vec::new(),
            placed: Rect::default(),
            ink: Ink::load(&context.paths.data, id),
            ink_unsaved: false,
            stroke: None,
            outline,
        })
    }

    fn remember(&mut self, page: usize, bounds: Bounds, canvas: Arc<Canvas>) {
        self.cache.retain(|(cached, size, _)| *cached != page || *size != bounds);
        if self.cache.len() >= CACHE {
            self.cache.remove(0);
        }
        self.cache.push((page, bounds, canvas));
    }

    /// 這頁的圖：快取、背景畫好的、或現在畫
    fn image(&mut self, page: usize, bounds: Bounds) -> Option<Arc<Canvas>> {
        if let Some((_, _, canvas)) = self.cache.iter().find(|(cached, size, _)| *cached == page && *size == bounds) {
            return Some(Arc::clone(canvas));
        }
        self.harvest(Some((page, bounds)));
        if let Some((_, _, canvas)) = self.cache.iter().find(|(cached, size, _)| *cached == page && *size == bounds) {
            return Some(Arc::clone(canvas));
        }
        let canvas = Arc::new(self.file.render(&self.pdf, page, bounds)?);
        self.remember(page, bounds, Arc::clone(&canvas));
        Some(canvas)
    }

    /// 收背景畫好的頁；`wanted` 是現在就要的那頁，已經排了就等它
    fn harvest(&mut self, wanted: Option<(usize, Bounds)>) {
        for ((page, bounds), canvas) in self.prefetcher.collect(wanted) {
            self.remember(page, bounds, Arc::new(canvas));
        }
    }

    /// 背景依序畫這些頁（已快取的、超出範圍的略過）
    fn prefetch(&mut self, pages: &[usize], bounds: Bounds) {
        self.harvest(None);
        let mut wanted: Vec<(usize, Bounds)> = Vec::new();
        for page in pages.iter().copied() {
            let cached = self.cache.iter().any(|(cached, size, _)| *cached == page && *size == bounds);
            if page < self.count && !cached && !wanted.contains(&(page, bounds)) {
                wanted.push((page, bounds));
            }
        }
        self.prefetcher.request(wanted);
    }

    fn page_number(&self) -> u32 {
        u32::try_from(self.page).unwrap_or(u32::MAX)
    }

    /// 螢幕座標轉成頁面比例
    fn normalize(&self, point: Point) -> [f32; 2] {
        let width = f32_from_i32(self.placed.width().max(1));
        let height = f32_from_i32(self.placed.height().max(1));
        [f32_from_i32(point.x - self.placed.left) / width, f32_from_i32(point.y - self.placed.top) / height]
    }

    const fn screen(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [
            multiply_add(x, f32_from_i32(self.placed.width()), f32_from_i32(self.placed.left)),
            multiply_add(y, f32_from_i32(self.placed.height()), f32_from_i32(self.placed.top)),
        ]
    }

    fn draw_stroke(&self, canvas: &mut Canvas, stroke: &Stroke) {
        let width = stroke.width * f32_from_i32(self.placed.width());
        let mut points = stroke.points.iter().map(|point| self.screen(*point));
        let Some(mut previous) = points.next() else { return };
        segment(canvas, previous, previous, width, BLACK);
        for next in points {
            segment(canvas, previous, next, width, BLACK);
            previous = next;
        }
    }

    /// 筆跡改了：先記著，閒下來再寫檔（`Document::persist`），抬筆後的灰階更新不用等寫檔
    const fn save_ink(&mut self) {
        self.ink_unsaved = true;
    }
}

impl Document for PdfDocument {
    fn draw(&mut self, canvas: &mut Canvas, frame: Rect, _context: &Context) {
        let bounds = (frame.width(), frame.height());
        if let Some(image) = self.image(self.page, bounds) {
            let (width, height) = (signed(image.width()), signed(image.height()));
            let left = frame.left + quotient(frame.width() - width, 2);
            let top = frame.top + quotient(frame.height() - height, 2);
            canvas.draw_canvas(&image, Point::new(left, top));
            self.placed = Rect::sized(left, top, width, height);
        }
        let strokes = self.ink.strokes(self.page_number()).to_vec();
        for stroke in &strokes {
            self.draw_stroke(canvas, stroke);
        }
        // 寫到一半時整頁重畫（例如狀態列的時鐘）也要畫出正在寫的這一筆，不然會從螢幕上消失
        if let Some((stroke, _, _)) = &self.stroke {
            let stroke = stroke.clone();
            self.draw_stroke(canvas, &stroke);
        }
    }

    /// 下一頁最常用、再來是這頁跳轉標記要去的頁、最後是上一頁；快取放得下的頁數為止。省電模式不畫
    fn prepare(&mut self, frame: Rect, context: &Context, targets: &[Position]) {
        if context.settings.power_saving {
            return;
        }
        let mut pages = vec![self.page + 1];
        pages.extend(targets.iter().filter_map(|target| match target {
            Position::Page { page } => usize::try_from(*page).ok(),
            Position::Text { .. } => None,
        }));
        pages.extend(self.page.checked_sub(1));
        pages.retain(|page| *page != self.page);
        pages.truncate(CACHE - 1);
        self.prefetch(&pages, (frame.width(), frame.height()));
    }

    fn turn(&mut self, forward: bool, _frame: Rect, _context: &Context) -> bool {
        let next = if forward { self.page + 1 } else { self.page.wrapping_sub(1) };
        if next >= self.count {
            return false;
        }
        self.page = next;
        self.stroke = None;
        true
    }

    fn pages_left(&self, forward: bool) -> Option<usize> {
        Some(if forward { self.count - 1 - self.page } else { self.page })
    }

    /// 在背景畫目前這頁
    fn warm(&mut self, frame: Rect, _context: &Context) {
        self.prefetch(&[self.page], (frame.width(), frame.height()));
    }

    fn position(&self) -> Position {
        Position::Page { page: self.page_number() }
    }

    fn shows(&self, position: Position, _frame: Rect, _context: &Context) -> bool {
        position == self.position()
    }

    fn go_to(&mut self, position: Position, _frame: Rect, _context: &Context) {
        if let Position::Page { page } = position {
            self.page = usize::try_from(page).unwrap_or(0).min(self.count - 1);
        }
    }

    fn fraction(&self) -> f32 {
        f32_from_usize(self.page + 1) / f32_from_usize(self.count)
    }

    /// `fraction` 的反向：第 n 頁顯示 n／頁數，所以 50% 是一半的那頁
    fn go_to_fraction(&mut self, fraction: f32, _frame: Rect, _context: &Context) {
        let page = index(ceil(fraction.clamp(0.0, 1.0) * f32_from_usize(self.count)));
        self.page = page.saturating_sub(1).min(self.count - 1);
    }

    fn at_end(&self) -> bool {
        self.page + 1 >= self.count
    }

    fn location(&self) -> String {
        format!("{}／{}", self.page + 1, self.count)
    }

    fn describe(&mut self, position: Position) -> String {
        let Position::Page { page } = position else { return String::new() };
        let page = usize::try_from(page).unwrap_or(0);
        let number = format!("第 {} 頁", page + 1);
        // 大綱裡最後一個在這頁或之前的項目
        let title = self.outline.iter().rev().find(|entry| entry.page <= page);
        title.map_or_else(|| number.clone(), |entry| format!("{number}　{}", entry.title))
    }

    fn contents(&self) -> Vec<Entry> {
        self.outline.iter().map(|entry| Entry { title: entry.title.clone(), depth: entry.depth }).collect()
    }

    /// 起點在目前這頁或之前的最後一項
    fn current_entry(&self) -> Option<usize> {
        self.outline.iter().rposition(|entry| entry.page <= self.page)
    }

    fn go_to_entry(&mut self, entry: usize, _frame: Rect, _context: &Context) {
        if let Some(found) = self.outline.get(entry) {
            self.page = found.page.min(self.count - 1);
        }
    }

    fn busy(&mut self) -> bool {
        self.harvest(None);
        self.prefetcher.busy()
    }

    fn full_bleed(&self) -> bool {
        true
    }

    fn inks(&self) -> bool {
        true
    }

    fn unsaved(&self) -> bool {
        self.ink_unsaved
    }

    fn persist(&mut self) {
        if !self.ink_unsaved {
            return;
        }
        self.ink_unsaved = false;
        // 存不了就放棄這一次（不留記錄）；之後再寫筆跡時會整份重寫
        let _ignored: Result<(), String> = self.ink.save(&self.data, &self.id);
    }

    fn pen(&mut self, pen: Pen, canvas: &mut Canvas, context: &Context) -> Inked {
        if pen.erase {
            let aspect = f32_from_i32(self.placed.height()) / f32_from_i32(self.placed.width().max(1));
            let radius = ERASER / f32_from_i32(self.placed.width().max(1));
            let page = self.page_number();
            let erased = self.ink.erase(page, self.normalize(pen.point), radius, aspect);
            if erased {
                self.save_ink();
                return Inked::Erased;
            }
            return Inked::Nothing;
        }
        match pen.phase {
            Phase::Down => {
                if !self.placed.contains(pen.point) {
                    return Inked::Nothing;
                }
                let width = context.settings.pen_width / f32_from_i32(self.placed.width().max(1));
                let stroke = Stroke { width, points: vec![self.normalize(pen.point)] };
                let at = [f32_from_i32(pen.point.x), f32_from_i32(pen.point.y)];
                let painted = segment(canvas, at, at, context.settings.pen_width, BLACK);
                self.stroke = Some((stroke, pen.point, painted));
                Inked::Painted(painted)
            }
            Phase::Move => {
                let Some(last) = self.stroke.as_ref().map(|(_, last, _)| *last) else { return Inked::Nothing };
                let normalized = self.normalize(pen.point);
                let from = [f32_from_i32(last.x), f32_from_i32(last.y)];
                let to = [f32_from_i32(pen.point.x), f32_from_i32(pen.point.y)];
                let painted = segment(canvas, from, to, context.settings.pen_width, BLACK);
                if let Some((stroke, previous, area)) = self.stroke.as_mut() {
                    stroke.points.push(normalized);
                    *previous = pen.point;
                    *area = area.union(painted);
                }
                Inked::Painted(painted)
            }
            Phase::Up => {
                let Some((stroke, _, area)) = self.stroke.take() else { return Inked::Nothing };
                self.ink.add(self.page_number(), stroke);
                self.save_ink();
                Inked::Finished(area)
            }
        }
    }
}
