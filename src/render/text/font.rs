//! 字型：讀 TrueType／OpenType 檔，排字（rustybuzz）、把字形畫成遮罩並快取。
//! 字形遮罩依「字形編號＋大小」快取，同一頁重複的字只光柵化一次。

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use harfrust::{Buffer, ShapeOptions, ShaperFont};
use skrifa::{DrawMemory, GlyphId, PathSink, ScalerFont};

use crate::base::geometry::Point;
use crate::base::numeric::{ceil, f32_from_i32, floor, index, multiply_add, round};
use crate::render::graphics::{Canvas, Mask, Rasterizer, Vector};

/// 字級的快取鍵精度：1/4 像素
const SIZE_STEPS: f32 = 4.0;

/// 一個畫好的字形：遮罩，與遮罩左上角相對於筆位置（基線上）的位移
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Glyph {
    pub mask: Mask,
    pub left: i32,
    pub top: i32,
}

/// 排好的一個字形：在這段文字裡的位置（橫排是水平、直排是往下，像素）、佔的長度，以及來自原文的哪個位元組。
/// 直排（`vertical`）才用到 `cross`、`drop`、`rotated`：
/// 直立的字，字形原點（橫排的基線起點）在欄中線往右 `cross`、筆位置往下 `drop`；
/// 轉向的字（西文、數字順時針轉 90 度），基線在欄中線往右 `cross`。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub glyph: u16,
    pub x: f32,
    pub y_offset: f32,
    pub advance: f32,
    pub cluster: usize,
    pub cross: f32,
    pub drop: f32,
    pub rotated: bool,
}

/// 一行文字的垂直量（像素）：基線以上、以下，與建議的行高
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineMetrics {
    pub ascent: f32,
    pub descent: f32,
    pub height: f32,
}

type GlyphKey = (u16, u32);

pub struct Font {
    path: PathBuf,
    face: skrifa::Font,
    units_per_em: f32,
    glyphs: Mutex<HashMap<GlyphKey, Arc<Glyph>>>,
}

impl fmt::Debug for Font {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Font").field("units_per_em", &self.units_per_em).finish_non_exhaustive()
    }
}

impl Font {
    /// 讀字型檔
    ///
    /// # Errors
    /// 讀不到檔案或不是字型檔時回傳原因
    pub fn load(path: &Path) -> Result<Self, String> {
        let data = fs::read(path).map_err(|error| format!("讀不到字型 {}：{error}", path.display()))?;
        let face = skrifa::Font::new(data, 0).ok_or_else(|| format!("{} 不是可用的字型檔", path.display()))?;
        let units_per_em = f32::from(face.units_per_em().max(1));
        Ok(Self { path: path.to_path_buf(), face, units_per_em, glyphs: Mutex::new(HashMap::new()) })
    }

    /// 字型檔的位置（PDF 沒內嵌中文字型時借用）
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub(super) const fn face(&self) -> &skrifa::Font {
        &self.face
    }

    pub(super) fn scale(&self, size: f32) -> f32 {
        size / self.units_per_em
    }

    #[must_use]
    pub fn metrics(&self, size: f32) -> LineMetrics {
        let scale = self.scale(size);
        let line = self.face.metrics().hhea_line.unwrap_or_default();
        let ascent = line.ascender.to_f32() * scale;
        let descent = -line.descender.to_f32() * scale;
        let gap = line.line_gap.to_f32() * scale;
        LineMetrics { ascent, descent, height: ascent + descent + gap }
    }

    /// 排字：回傳每個字形的位置（由左到右）
    #[must_use]
    pub fn shape(&self, text: &str, size: f32) -> Vec<Placed> {
        let mut buffer = Buffer::new();
        buffer.push_str(text);
        buffer.guess_segment_properties();
        if harfrust::shape(&ShaperFont::new(&self.face), &mut buffer, ShapeOptions::new()).is_err() {
            return Vec::new();
        }
        let scale = self.scale(size);
        let mut x = 0.0;
        buffer
            .glyph_infos()
            .iter()
            .zip(buffer.glyph_positions())
            .map(|(info, position)| {
                let advance = f32_from_i32(position.x_advance) * scale;
                let placed = Placed {
                    glyph: u16::try_from(info.glyph_id).unwrap_or(0),
                    x: multiply_add(f32_from_i32(position.x_offset), scale, x),
                    y_offset: f32_from_i32(position.y_offset) * scale,
                    advance,
                    cluster: usize::try_from(info.cluster).unwrap_or(0),
                    cross: 0.0,
                    drop: 0.0,
                    rotated: false,
                };
                x += advance;
                placed
            })
            .collect()
    }

    /// 文字的寬度（像素）
    #[must_use]
    pub fn width(&self, text: &str, size: f32) -> f32 {
        self.shape(text, size).iter().map(|placed| placed.advance).sum()
    }

    /// 字形遮罩（有快取）
    #[must_use]
    pub fn glyph(&self, glyph: u16, size: f32) -> Arc<Glyph> {
        let key = (glyph, u32::try_from(round(size * SIZE_STEPS)).unwrap_or(0));
        let cached = self.glyphs.lock().unwrap_or_else(PoisonError::into_inner).get(&key).map(Arc::clone);
        cached.unwrap_or_else(|| {
            let rendered = Arc::new(self.render(glyph, size));
            self.glyphs.lock().unwrap_or_else(PoisonError::into_inner).insert(key, Arc::clone(&rendered));
            rendered
        })
    }

    fn render(&self, glyph: u16, size: f32) -> Glyph {
        let scaler = ScalerFont::unhinted(self.face.clone(), Some(size));
        let Some(outline) = scaler.outline(GlyphId::new(u32::from(glyph))) else { return Glyph::default() };
        let mut path = Recorder::default();
        if outline.draw(DrawMemory::Scratch, &mut path).is_err() || path.elements.is_empty() {
            return Glyph::default();
        }
        let (left, top, right, bottom) = path.bounds();
        let (left, top) = (floor(left), ceil(top));
        let (width, height) = (index(ceil(right) - left), index(top - floor(bottom)));
        if width == 0 || height == 0 {
            return Glyph::default();
        }
        let mut rasterizer = Rasterizer::new(width, height);
        let origin = (f32_from_i32(left), f32_from_i32(top));
        let point = |x: f32, y: f32| Vector::new(x - origin.0, origin.1 - y);
        for element in path.elements {
            match element {
                Element::Move(x, y) => rasterizer.move_to(point(x, y)),
                Element::Line(x, y) => rasterizer.line_to(point(x, y)),
                Element::Quad(cx, cy, x, y) => rasterizer.quad_to(point(cx, cy), point(x, y)),
                Element::Cubic(c0x, c0y, c1x, c1y, x, y) => {
                    rasterizer.cubic_to(point(c0x, c0y), point(c1x, c1y), point(x, y));
                }
                Element::Close => rasterizer.close(),
            }
        }
        Glyph { mask: rasterizer.finish(), left, top: -top }
    }

    /// 在基線 `origin` 畫出排好的字形
    pub fn draw(&self, canvas: &mut Canvas, placed: &[Placed], origin: Point, size: f32, gray: u8) {
        for item in placed {
            let glyph = self.glyph(item.glyph, size);
            let pen_x = origin.x + round(item.x);
            let pen_y = origin.y - round(item.y_offset);
            canvas.draw_mask(&glyph.mask, Point::new(pen_x + glyph.left, pen_y + glyph.top), gray);
        }
    }

    /// 排字並畫出一段文字，回傳寬度
    pub fn draw_text(&self, canvas: &mut Canvas, text: &str, origin: Point, size: f32, gray: u8) -> i32 {
        let placed = self.shape(text, size);
        self.draw(canvas, &placed, origin, size, gray);
        round(placed.iter().map(|item| item.advance).sum())
    }

    /// 放不下 `max_width` 時從尾端截斷並加上「…」
    #[must_use]
    pub fn fit(&self, text: &str, size: f32, max_width: i32) -> String {
        if round(self.width(text, size)) <= max_width {
            return text.to_owned();
        }
        let budget = f32_from_i32(max_width) - self.width("…", size);
        let mut used = 0.0;
        let mut end = text.len();
        for item in self.shape(text, size) {
            if used + item.advance > budget {
                end = item.cluster;
                break;
            }
            used += item.advance;
        }
        let kept = text.get(..end).unwrap_or_default();
        format!("{kept}…")
    }

    /// 字型有沒有這個字
    #[must_use]
    pub fn has(&self, character: char) -> bool {
        self.face.charmap().map_unicode(character).is_some()
    }

    /// 目前快取了幾個字形
    #[must_use]
    pub fn cached_glyphs(&self) -> usize {
        self.glyphs.lock().unwrap_or_else(PoisonError::into_inner).len()
    }
}

/// 字形輪廓的一段（像素、y 向上）
#[derive(Debug, Clone, Copy)]
enum Element {
    Move(f32, f32),
    Line(f32, f32),
    Quad(f32, f32, f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

/// 先記下輪廓，算出外框後再光柵化
#[derive(Debug, Default)]
struct Recorder {
    elements: Vec<Element>,
}

impl Recorder {
    /// 外框：左、上、右、下（y 向上，上大於下）
    fn bounds(&self) -> (f32, f32, f32, f32) {
        let mut bounds = (f32::MAX, f32::MIN, f32::MIN, f32::MAX);
        let mut include = |x: f32, y: f32| {
            bounds = (bounds.0.min(x), bounds.1.max(y), bounds.2.max(x), bounds.3.min(y));
        };
        for element in &self.elements {
            match *element {
                Element::Move(x, y) | Element::Line(x, y) => include(x, y),
                Element::Quad(cx, cy, x, y) => {
                    include(cx, cy);
                    include(x, y);
                }
                Element::Cubic(c0x, c0y, c1x, c1y, x, y) => {
                    include(c0x, c0y);
                    include(c1x, c1y);
                    include(x, y);
                }
                Element::Close => {}
            }
        }
        bounds
    }
}

impl PathSink for Recorder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.elements.push(Element::Move(x, y));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.elements.push(Element::Line(x, y));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.elements.push(Element::Quad(cx0, cy0, x, y));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.elements.push(Element::Cubic(cx0, cy0, cx1, cy1, x, y));
    }

    fn close(&mut self) {
        self.elements.push(Element::Close);
    }
}

/// 排好的字形的總寬度（像素）
#[must_use]
pub fn width_of(placed: &[Placed]) -> i32 {
    round(placed.iter().map(|item| item.advance).sum())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font() -> Font {
        Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).expect("Iansui")
    }

    #[test]
    fn chinese_and_latin_text_is_shaped_left_to_right() {
        let font = font();
        let placed = font.shape("目錄 TOC", 40.0);
        assert_eq!(placed.len(), 6);
        assert!(placed.windows(2).all(|pair| pair[0].x < pair[1].x));
        assert_eq!(placed[1].cluster, "目".len());
        assert!(font.has('錄') && font.has('A'));
    }

    #[test]
    fn glyphs_are_cached_per_size_and_drawn_dark() {
        let font = font();
        let mut canvas = Canvas::new(120, 60, 255);
        let width = font.draw_text(&mut canvas, "書", Point::new(10, 45), 40.0, 0);
        assert!(width > 30);
        assert!(canvas.pixels().iter().filter(|pixel| **pixel < 128).count() > 50, "字有畫出來");
        let before = font.cached_glyphs();
        let _same = font.glyph(font.shape("書", 40.0)[0].glyph, 40.0);
        assert_eq!(font.cached_glyphs(), before, "同一個字同一個大小不重畫");
    }

    #[test]
    fn long_text_is_cut_with_an_ellipsis() {
        let font = font();
        let fitted = font.fit("一本書名非常非常長的小說", 30.0, 150);
        assert!(fitted.ends_with('…'), "{fitted}");
        assert!(width_of(&font.shape(&fitted, 30.0)) <= 150, "{fitted}");
        assert_eq!(font.fit("短", 30.0, 150), "短");
    }
}
