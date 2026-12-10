//! 圖示：`assets/icons/` 的 SVG（24×24、線條 2）畫成遮罩，依名稱與大小快取。
//! 只讀 `<path d="…">`：預設是描邊（圓頭、圓角），`fill="currentColor"` 的 path 是填滿。

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use kurbo::{Affine, BezPath, Cap, Join, PathEl, Stroke, StrokeOpts};

use crate::base::numeric::{f32_from_f64, f32_from_usize, index};
use crate::render::graphics::{Mask, Rasterizer, Vector};

/// SVG 的座標範圍
const VIEW_BOX: f64 = 24.0;
const STROKE_WIDTH: f64 = 2.0;
/// 線條轉輪廓的誤差（圖示座標）
const TOLERANCE: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Back,
    ChevronLeft,
    ChevronRight,
    Menu,
    Contents,
    Bookmark,
    BookmarkFilled,
    Pen,
    Light,
    Warmth,
    Rotate,
    TextSize,
    Close,
    Minus,
    Plus,
    Book,
    Sort,
    Filter,
    Power,
    Exit,
    Usb,
    Jump,
    Flip,
    Battery,
}

impl Icon {
    const fn source(self) -> &'static str {
        match self {
            Self::Back => include_str!("../../../assets/icons/back.svg"),
            Self::ChevronLeft => include_str!("../../../assets/icons/chevron-left.svg"),
            Self::ChevronRight => include_str!("../../../assets/icons/chevron-right.svg"),
            Self::Menu => include_str!("../../../assets/icons/menu.svg"),
            Self::Contents => include_str!("../../../assets/icons/contents.svg"),
            Self::Bookmark => include_str!("../../../assets/icons/bookmark.svg"),
            Self::BookmarkFilled => include_str!("../../../assets/icons/bookmark-filled.svg"),
            Self::Pen => include_str!("../../../assets/icons/pen.svg"),
            Self::Light => include_str!("../../../assets/icons/light.svg"),
            Self::Warmth => include_str!("../../../assets/icons/warmth.svg"),
            Self::Rotate => include_str!("../../../assets/icons/rotate.svg"),
            Self::TextSize => include_str!("../../../assets/icons/text-size.svg"),
            Self::Close => include_str!("../../../assets/icons/close.svg"),
            Self::Minus => include_str!("../../../assets/icons/minus.svg"),
            Self::Plus => include_str!("../../../assets/icons/plus.svg"),
            Self::Book => include_str!("../../../assets/icons/book.svg"),
            Self::Sort => include_str!("../../../assets/icons/sort.svg"),
            Self::Filter => include_str!("../../../assets/icons/filter.svg"),
            Self::Power => include_str!("../../../assets/icons/power.svg"),
            Self::Exit => include_str!("../../../assets/icons/exit.svg"),
            Self::Usb => include_str!("../../../assets/icons/usb.svg"),
            Self::Jump => include_str!("../../../assets/icons/jump.svg"),
            Self::Flip => include_str!("../../../assets/icons/flip.svg"),
            Self::Battery => include_str!("../../../assets/icons/battery.svg"),
        }
    }
}

/// 一個 `<path>`：路徑資料，與是否填滿
fn paths(svg: &str) -> Vec<(&str, bool)> {
    svg.split("<path")
        .skip(1)
        .filter_map(|element| {
            let element = element.split('>').next()?;
            let data = element.split(" d=\"").nth(1)?.split('"').next()?;
            Some((data, element.contains("fill=\"currentColor\"")))
        })
        .collect()
}

/// 把 SVG 畫成 `size`×`size` 的遮罩
#[must_use]
pub fn render(svg: &str, size: usize) -> Mask {
    let scale = f64::from(u32::try_from(size).unwrap_or(0)) / VIEW_BOX;
    let transform = Affine::scale(scale);
    let mut rasterizer = Rasterizer::new(size, size);
    let style = Stroke::new(STROKE_WIDTH).with_caps(Cap::Round).with_join(Join::Round);
    for (data, filled) in paths(svg) {
        let Ok(path) = BezPath::from_svg(data) else { continue };
        let outline = if filled { path } else { kurbo::stroke(path, &style, &StrokeOpts::default(), TOLERANCE) };
        trace(&mut rasterizer, &(transform * outline));
    }
    rasterizer.finish()
}

fn trace(rasterizer: &mut Rasterizer, path: &BezPath) {
    let point = |p: kurbo::Point| Vector::new(f32_from_f64(p.x), f32_from_f64(p.y));
    for element in path.elements() {
        match *element {
            PathEl::MoveTo(to) => rasterizer.move_to(point(to)),
            PathEl::LineTo(to) => rasterizer.line_to(point(to)),
            PathEl::QuadTo(control, to) => rasterizer.quad_to(point(control), point(to)),
            PathEl::CurveTo(first, second, to) => rasterizer.cubic_to(point(first), point(second), point(to)),
            PathEl::ClosePath => rasterizer.close(),
        }
    }
}

/// 畫好的圖示快取
#[derive(Debug, Default)]
pub struct Icons {
    cache: Mutex<HashMap<(Icon, usize), Arc<Mask>>>,
}

impl Icons {
    #[must_use]
    pub fn get(&self, icon: Icon, size: usize) -> Arc<Mask> {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(cache.entry((icon, size)).or_insert_with(|| Arc::new(render(icon.source(), size))))
    }
}

/// 遮罩被蓋到的比例（0～1），測試與除錯用
#[must_use]
pub fn ink(mask: &Mask) -> f32 {
    let total: usize = mask.coverage.iter().map(|value| usize::from(*value)).sum();
    f32_from_usize(total) / f32_from_usize((mask.width * mask.height * 255).max(1))
}

/// 遮罩第 `row` 列第 `column` 欄的覆蓋率
#[must_use]
pub fn coverage_at(mask: &Mask, column: i32, row: i32) -> u8 {
    mask.row(index(row)).get(index(column)).copied().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Icon; 24] = [
        Icon::Back,
        Icon::ChevronLeft,
        Icon::ChevronRight,
        Icon::Menu,
        Icon::Contents,
        Icon::Bookmark,
        Icon::BookmarkFilled,
        Icon::Pen,
        Icon::Light,
        Icon::Warmth,
        Icon::Rotate,
        Icon::TextSize,
        Icon::Close,
        Icon::Minus,
        Icon::Plus,
        Icon::Book,
        Icon::Sort,
        Icon::Filter,
        Icon::Power,
        Icon::Exit,
        Icon::Usb,
        Icon::Jump,
        Icon::Flip,
        Icon::Battery,
    ];

    #[test]
    fn every_icon_draws_something_but_not_a_filled_square() {
        let icons = Icons::default();
        for icon in ALL {
            let mask = icons.get(icon, 72);
            let amount = ink(&mask);
            assert!(amount > 0.02 && amount < 0.6, "{icon:?} 覆蓋 {amount}");
        }
    }

    #[test]
    fn strokes_and_fills_land_where_the_svg_says() {
        let minus = render(Icon::Minus.source(), 24);
        assert_eq!(coverage_at(&minus, 12, 12), 255, "橫線中間");
        assert_eq!(coverage_at(&minus, 12, 5), 0, "線外面");
        let filled = render(Icon::BookmarkFilled.source(), 24);
        assert_eq!(coverage_at(&filled, 12, 8), 255, "填滿的書籤裡面");
    }
}
