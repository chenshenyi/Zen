//! 繪圖：灰階畫布與向量輪廓的光柵化。

pub mod canvas;
pub mod raster;

pub use canvas::Canvas;
pub use raster::{Mask, Rasterizer, Vector};
