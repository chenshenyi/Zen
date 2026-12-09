//! 文字：字型、排字與字形快取。

pub mod font;
pub mod vertical;

pub use font::{Font, LineMetrics, Placed};
pub use vertical::{draw_vertical, shape_vertical};
