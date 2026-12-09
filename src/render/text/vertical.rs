//! 直排：由上往下排字、畫字。
//!
//! - 中日文字、全形標點與「…—」用字型的直排資料排（harfrust 由上往下，套用字型的 `vert`：
//!   「」變成﹁﹂、……變成︙、——變成︱；字寬置中在欄裡）。
//! - 其他字（西文、數字、空白）照橫排排好，整段順時針轉 90 度，字頭朝右。

use harfrust::{Buffer, Direction, ShapeOptions, ShaperFont};

use super::font::{Font, Placed};
use crate::base::geometry::Point;
use crate::base::numeric::{f32_from_i32, round};
use crate::render::graphics::Canvas;

/// 直排時直立排的字：中日韓文字與全形符號，以及中文常用、字型有直排字形的標點
fn upright(character: char) -> bool {
    matches!(u32::from(character), 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFE10..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
        || "…‥—–―·‧“”‘’".contains(character)
}

/// 同一種排法（直立或轉向）連在一起的一段：在原文的位元組範圍
fn runs(text: &str) -> Vec<(usize, usize, bool)> {
    let mut found: Vec<(usize, usize, bool)> = Vec::new();
    for (start, character) in text.char_indices() {
        let end = start + character.len_utf8();
        let kind = upright(character);
        match found.last_mut() {
            Some(run) if run.2 == kind => run.1 = end,
            _ => found.push((start, end, kind)),
        }
    }
    found
}

/// 用字型的直排資料排一段直立的字；`pen` 是這段開始的位置
fn shape_upright(font: &Font, text: &str, size: f32, (pen, base): (f32, usize)) -> Vec<Placed> {
    let mut buffer = Buffer::new();
    buffer.push_str(text);
    buffer.guess_segment_properties();
    buffer.set_direction(Direction::TopToBottom);
    if harfrust::shape(&ShaperFont::new(font.face()), &mut buffer, ShapeOptions::new()).is_err() {
        return Vec::new();
    }
    let scale = font.scale(size);
    let mut y = pen;
    buffer
        .glyph_infos()
        .iter()
        .zip(buffer.glyph_positions())
        .map(|(info, position)| {
            // 由上往下時 y_advance 是負的；位移是字形原點相對於筆位置（y 向上）
            let advance = -f32_from_i32(position.y_advance) * scale;
            let placed = Placed {
                glyph: u16::try_from(info.glyph_id).unwrap_or(0),
                x: y,
                y_offset: 0.0,
                advance,
                cluster: base + usize::try_from(info.cluster).unwrap_or(0),
                cross: f32_from_i32(position.x_offset) * scale,
                drop: -f32_from_i32(position.y_offset) * scale,
                rotated: false,
            };
            y += advance;
            placed
        })
        .collect()
}

/// 直排排字：每個字形的 `x` 是由上往下的位置
#[must_use]
pub fn shape_vertical(font: &Font, text: &str, size: f32) -> Vec<Placed> {
    let metrics = font.metrics(size);
    // 轉向的字：字身（基線上 ascent、下 descent）置中在欄裡
    let sideways = (metrics.descent - metrics.ascent) / 2.0;
    let mut pen = 0.0;
    let mut placed = Vec::new();
    for (start, end, kind) in runs(text) {
        let run = text.get(start..end).unwrap_or_default();
        let shaped: Vec<Placed> = if kind {
            shape_upright(font, run, size, (pen, start))
        } else {
            font.shape(run, size)
                .into_iter()
                .map(|glyph| Placed {
                    x: pen + glyph.x,
                    cluster: start + glyph.cluster,
                    cross: sideways + glyph.y_offset,
                    drop: 0.0,
                    rotated: true,
                    y_offset: 0.0,
                    ..glyph
                })
                .collect()
        };
        pen = shaped.iter().fold(pen, |furthest, glyph| furthest.max(glyph.x + glyph.advance));
        placed.extend(shaped);
    }
    placed
}

/// 畫一欄直排的字：`origin` 是欄中線的頂端
pub fn draw_vertical(font: &Font, canvas: &mut Canvas, placed: &[Placed], origin: Point, size: f32, gray: u8) {
    for item in placed {
        let glyph = font.glyph(item.glyph, size);
        let pen_y = origin.y + round(item.x);
        if item.rotated {
            // 順時針轉 90 度：字形左上角相對於基線的位移 (left, top) 變成 (-top - 高, left)
            let mask = glyph.mask.rotated_clockwise();
            let baseline = origin.x + round(item.cross);
            let height = i32::try_from(glyph.mask.height).unwrap_or(0);
            canvas.draw_mask(&mask, Point::new(baseline - glyph.top - height, pen_y + glyph.left), gray);
        } else {
            let x = origin.x + round(item.cross);
            let y = pen_y + round(item.drop);
            canvas.draw_mask(&glyph.mask, Point::new(x + glyph.left, y + glyph.top), gray);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn font() -> Font {
        Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).expect("Iansui")
    }

    #[test]
    fn chinese_runs_down_and_brackets_take_vertical_forms() {
        let font = font();
        let placed = shape_vertical(&font, "「天地」", 40.0);
        assert_eq!(placed.len(), 4);
        assert!(placed.windows(2).all(|pair| pair[0].x < pair[1].x), "由上往下");
        assert!(placed.iter().all(|glyph| !glyph.rotated));
        let horizontal = font.shape("「", 40.0)[0].glyph;
        assert_ne!(placed[0].glyph, horizontal, "「換成直排字形");
        assert!((40.0..46.0).contains(&placed[1].advance), "中文字約佔一個字高：{}", placed[1].advance);
        assert!((placed[1].cross + 20.0).abs() < 0.5, "字寬置中：{}", placed[1].cross);
    }

    #[test]
    fn latin_turns_sideways_and_clusters_point_into_the_text() {
        let font = font();
        let placed = shape_vertical(&font, "第3章abc", 40.0);
        assert_eq!(placed.iter().filter(|glyph| glyph.rotated).count(), 4, "3、a、b、c 轉向");
        assert_eq!(placed[1].cluster, "第".len());
        assert!(placed.windows(2).all(|pair| pair[0].x < pair[1].x));
        let mut canvas = Canvas::new(100, 300, 255);
        draw_vertical(&font, &mut canvas, &placed, Point::new(50, 10), 40.0, 0);
        assert!(canvas.pixels().iter().filter(|pixel| **pixel < 128).count() > 100, "有畫出來");
    }
}
