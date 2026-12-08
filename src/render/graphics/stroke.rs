//! 筆畫：粗細 `width` 的圓頭線段，依像素中心到線段的距離算覆蓋率（反鋸齒）。

use super::canvas::{Canvas, blend};
use crate::base::geometry::Rect;
use crate::base::numeric::{byte, ceil, f32_from_usize, floor, index};
use crate::data::ink::distance_to_segment;

/// 畫一段，回傳畫到的範圍
pub fn segment(canvas: &mut Canvas, from: [f32; 2], to: [f32; 2], width: f32, gray: u8) -> Rect {
    let radius = (width * 0.5).max(0.5);
    let reach = radius + 1.0;
    let bounds = Rect::new(
        floor(from[0].min(to[0]) - reach),
        floor(from[1].min(to[1]) - reach),
        ceil(from[0].max(to[0]) + reach),
        ceil(from[1].max(to[1]) + reach),
    );
    let Some(area) = bounds.intersection(canvas.rect()) else { return Rect::default() };
    for y in index(area.top)..index(area.bottom) {
        let center_y = f32_from_usize(y) + 0.5;
        for x in index(area.left)..index(area.right) {
            let distance = distance_to_segment([f32_from_usize(x) + 0.5, center_y], from, to);
            let coverage = (radius + 0.5 - distance).clamp(0.0, 1.0);
            if coverage > 0.0 {
                let current = canvas.pixel(x, y);
                canvas.set_pixel(x, y, blend(current, gray, byte(coverage * 255.0)));
            }
        }
    }
    area
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::geometry::Point;

    #[test]
    fn a_thick_line_is_solid_in_the_middle_and_soft_at_the_edge() {
        let mut canvas = Canvas::new(40, 20, 255);
        let painted = segment(&mut canvas, [5.0, 10.0], [35.0, 10.0], 5.0, 0);
        assert!(painted.contains(Point::new(20, 10)));
        assert_eq!(canvas.pixel(20, 10), 0, "中間全黑");
        assert_eq!(canvas.pixel(20, 2), 255, "線外是白的");
        let edge = canvas.pixel(20, 12);
        assert!(edge > 0 && edge < 255, "邊緣是灰的：{edge}");
    }
}
