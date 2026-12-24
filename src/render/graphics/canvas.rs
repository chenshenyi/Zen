//! 灰階畫布：一個像素一個位元組（0 黑、255 白），逐列由上而下。整個畫面、PDF 頁面、圖片都用它。

use std::io::Write;

use super::raster::Mask;
use crate::base::geometry::{Point, Rect};
use crate::base::numeric::{index, quotient_usize, scale_byte, signed};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Canvas {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

impl Canvas {
    #[must_use]
    pub fn new(width: usize, height: usize, gray: u8) -> Self {
        Self { width, height, pixels: vec![gray; width.saturating_mul(height)] }
    }

    /// 由既有的像素建立；長度不符時回傳 None
    #[must_use]
    pub fn from_pixels(width: usize, height: usize, pixels: Vec<u8>) -> Option<Self> {
        (pixels.len() == width.saturating_mul(height)).then_some(Self { width, height, pixels })
    }

    #[must_use]
    pub const fn width(&self) -> usize {
        self.width
    }

    #[must_use]
    pub const fn height(&self) -> usize {
        self.height
    }

    #[must_use]
    pub fn rect(&self) -> Rect {
        Rect::new(0, 0, signed(self.width), signed(self.height))
    }

    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    #[must_use]
    pub fn row(&self, y: usize) -> &[u8] {
        let start = y.saturating_mul(self.width);
        self.pixels.get(start..start.saturating_add(self.width)).unwrap_or_default()
    }

    /// 一個像素；超出畫布時是白的
    #[must_use]
    pub fn pixel(&self, x: usize, y: usize) -> u8 {
        if x >= self.width {
            return u8::MAX;
        }
        self.pixels.get(y.saturating_mul(self.width).saturating_add(x)).copied().unwrap_or(u8::MAX)
    }

    pub fn set_pixel(&mut self, x: usize, y: usize, gray: u8) {
        if x < self.width
            && let Some(pixel) = self.pixels.get_mut(y.saturating_mul(self.width).saturating_add(x))
        {
            *pixel = gray;
        }
    }

    fn row_mut(&mut self, y: usize) -> &mut [u8] {
        let start = y.saturating_mul(self.width);
        let end = start.saturating_add(self.width);
        self.pixels.get_mut(start..end).unwrap_or_default()
    }

    /// 矩形跟畫布的交集，轉成列與欄的範圍
    fn clip(&self, rect: Rect) -> Option<(usize, usize, usize, usize)> {
        let rect = rect.intersection(self.rect())?;
        Some((index(rect.left), index(rect.top), index(rect.right), index(rect.bottom)))
    }

    pub fn fill(&mut self, gray: u8) {
        self.pixels.fill(gray);
    }

    pub fn fill_rect(&mut self, rect: Rect, gray: u8) {
        let Some((left, top, right, bottom)) = self.clip(rect) else { return };
        for y in top..bottom {
            if let Some(span) = self.row_mut(y).get_mut(left..right) {
                span.fill(gray);
            }
        }
    }

    /// 整張變成黑白：比 `below` 深的是黑，其他是白
    pub fn threshold(&mut self, below: u8) {
        for pixel in &mut self.pixels {
            *pixel = if *pixel < below { 0 } else { u8::MAX };
        }
    }

    /// 反白（深淺互換）
    pub fn invert(&mut self, rect: Rect) {
        let Some((left, top, right, bottom)) = self.clip(rect) else { return };
        for y in top..bottom {
            for pixel in self.row_mut(y).get_mut(left..right).unwrap_or_default() {
                *pixel = u8::MAX - *pixel;
            }
        }
    }

    /// 用遮罩的覆蓋率把 `gray` 疊上去，遮罩左上角放在 `origin`
    pub fn draw_mask(&mut self, mask: &Mask, origin: Point, gray: u8) {
        let target = Rect::sized(origin.x, origin.y, signed(mask.width), signed(mask.height));
        let Some((left, top, right, bottom)) = self.clip(target) else { return };
        let skip_x = index(signed(left) - origin.x);
        for y in top..bottom {
            let source = mask.row(index(signed(y) - origin.y));
            let destination = self.row_mut(y).get_mut(left..right).unwrap_or_default();
            for (pixel, coverage) in destination.iter_mut().zip(source.iter().skip(skip_x)) {
                *pixel = blend(*pixel, gray, *coverage);
            }
        }
    }

    /// 把 `source` 原尺寸複製到 `origin`
    pub fn draw_canvas(&mut self, source: &Self, origin: Point) {
        let target = Rect::sized(origin.x, origin.y, signed(source.width), signed(source.height));
        let Some((left, top, right, bottom)) = self.clip(target) else { return };
        let skip_x = index(signed(left) - origin.x);
        for y in top..bottom {
            let from = source.row(index(signed(y) - origin.y)).get(skip_x..).unwrap_or_default();
            let into = self.row_mut(y).get_mut(left..right).unwrap_or_default();
            let count = into.len().min(from.len());
            if let (Some(into), Some(from)) = (into.get_mut(..count), from.get(..count)) {
                into.copy_from_slice(from);
            }
        }
    }

    /// 從同樣大小的 `source` 複製 `rect` 這一塊
    pub fn copy_rect(&mut self, source: &Self, rect: Rect) {
        if (self.width, self.height) != (source.width, source.height) {
            return;
        }
        let Some((left, top, right, bottom)) = self.clip(rect) else { return };
        for y in top..bottom {
            let from = source.row(y).get(left..right).unwrap_or_default();
            if let Some(into) = self.row_mut(y).get_mut(left..right) {
                into.copy_from_slice(from);
            }
        }
    }

    /// 把 `source` 縮放到 `target`：縮小時取來源範圍的平均，放大時取最近的像素
    pub fn draw_scaled(&mut self, source: &Self, target: Rect) {
        if target.is_empty() || source.width == 0 || source.height == 0 {
            return;
        }
        let target_width = index(target.width());
        let target_height = index(target.height());
        let columns: Vec<(usize, usize)> =
            (0..target_width).map(|x| footprint(x, target_width, source.width)).collect();
        for y in 0..target_height {
            let Some(row_y) = target.top.checked_add(signed(y)).and_then(|value| usize::try_from(value).ok()) else {
                continue;
            };
            if row_y >= self.height {
                break;
            }
            let (source_top, source_bottom) = footprint(y, target_height, source.height);
            for (x, (source_left, source_right)) in columns.iter().enumerate() {
                let column = signed(x) + target.left;
                let Ok(column) = usize::try_from(column) else { continue };
                if column >= self.width {
                    break;
                }
                let value = source.average(*source_left, *source_right, source_top, source_bottom);
                if let Some(pixel) = self.pixels.get_mut(row_y * self.width + column) {
                    *pixel = value;
                }
            }
        }
    }

    fn average(&self, left: usize, right: usize, top: usize, bottom: usize) -> u8 {
        let mut sum = 0_usize;
        let mut count = 0_usize;
        for y in top..bottom {
            for pixel in self.row(y).get(left..right).unwrap_or_default() {
                sum += usize::from(*pixel);
                count += 1;
            }
        }
        u8::try_from(quotient_usize(sum + quotient_usize(count, 2), count)).unwrap_or(u8::MAX)
    }

    /// 跟 `previous` 不同的像素的外框；完全相同（或大小不同時視為全部）
    #[must_use]
    pub fn changed_rect(&self, previous: &Self) -> Option<Rect> {
        if self.width != previous.width || self.height != previous.height {
            return Some(self.rect());
        }
        let rows: Vec<usize> = (0..self.height).filter(|y| self.row(*y) != previous.row(*y)).collect();
        let (&top, &bottom) = (rows.first()?, rows.last()?);
        let mut left = self.width;
        let mut right = 0;
        for y in rows {
            let mut pairs = self.row(y).iter().zip(previous.row(y));
            if let Some(first) = pairs.clone().position(|(now, before)| now != before) {
                left = left.min(first);
            }
            if let Some(last) = pairs.rposition(|(now, before)| now != before) {
                right = right.max(last + 1);
            }
        }
        Some(Rect::new(signed(left), signed(top), signed(right), signed(bottom + 1)))
    }

    /// 存成 8 位元灰階 PNG
    ///
    /// # Errors
    /// 寫入失敗時回傳原因
    pub fn write_png(&self, writer: impl Write) -> Result<(), String> {
        let width = u32::try_from(self.width).map_err(|error| error.to_string())?;
        let height = u32::try_from(self.height).map_err(|error| error.to_string())?;
        let mut encoder = png::Encoder::new(writer, width, height);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::Eight);
        let mut png = encoder.write_header().map_err(|error| error.to_string())?;
        png.write_image_data(&self.pixels).map_err(|error| error.to_string())
    }
}

/// 在 `background` 上疊 `gray`，覆蓋率 `coverage`（0～255）
#[must_use]
pub fn blend(background: u8, gray: u8, coverage: u8) -> u8 {
    scale_byte(background, u8::MAX - coverage).saturating_add(scale_byte(gray, coverage))
}

/// 目標第 `position` 格（共 `target` 格）對應到來源的範圍（共 `source` 格），至少一格
fn footprint(position: usize, target: usize, source: usize) -> (usize, usize) {
    let start = quotient_usize(position * source, target);
    let end = quotient_usize((position + 1) * source, target).max(start + 1).min(source);
    (start.min(source.saturating_sub(1)), end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_blend_and_are_clipped_to_the_canvas() {
        let mut canvas = Canvas::new(3, 2, 255);
        let mask = Mask { width: 2, height: 2, coverage: vec![255, 128, 0, 255] };
        canvas.draw_mask(&mask, Point::new(2, 0), 0);
        assert_eq!(canvas.row(0), [255, 255, 0]);
        assert_eq!(canvas.row(1), [255, 255, 255]);
        canvas.draw_mask(&mask, Point::new(-1, 0), 0);
        assert_eq!(canvas.row(0), [127, 255, 0], "遮罩的第二欄落在畫布第一格");
    }

    #[test]
    fn scaling_down_averages_and_scaling_up_repeats() {
        let source = Canvas::from_pixels(4, 1, vec![0, 100, 200, 255]).unwrap();
        let mut small = Canvas::new(2, 1, 9);
        small.draw_scaled(&source, small.rect());
        assert_eq!(small.pixels(), [50, 228]);
        let mut big = Canvas::new(8, 1, 9);
        big.draw_scaled(&source, big.rect());
        assert_eq!(big.pixels(), [0, 0, 100, 100, 200, 200, 255, 255]);
    }

    #[test]
    fn the_changed_rectangle_is_the_bounding_box_of_differences() {
        let before = Canvas::new(6, 5, 255);
        let mut after = before.clone();
        assert_eq!(after.changed_rect(&before), None);
        after.fill_rect(Rect::new(1, 1, 2, 2), 0);
        after.fill_rect(Rect::new(4, 3, 5, 4), 0);
        assert_eq!(after.changed_rect(&before), Some(Rect::new(1, 1, 5, 4)));
    }
}
