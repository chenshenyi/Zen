//! 向量輪廓轉成覆蓋率遮罩（字形、圖示）：每條邊把「有號面積」累加到所在的格子，
//! 再逐列累計，得到每個像素被輪廓蓋住的比例。曲線先切成折線。
//! 適用於同向或反向（挖洞）的封閉輪廓；重疊的同向輪廓覆蓋率封頂為 1。

use crate::base::numeric::{byte, ceil, f32_from_i32, f32_from_usize, floor, index, multiply_add};

/// 覆蓋率遮罩：0 沒有蓋到、255 全蓋，逐列由上而下
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Mask {
    pub width: usize,
    pub height: usize,
    pub coverage: Vec<u8>,
}

impl Mask {
    /// 順時針轉 90 度：寬高對調，原本的第 `y` 列變成右數第 `y` 欄
    #[must_use]
    pub fn rotated_clockwise(&self) -> Self {
        let (width, height) = (self.height, self.width);
        let mut coverage = vec![0; width * height];
        for (y, row) in self.coverage.chunks(self.width.max(1)).enumerate() {
            for (x, value) in row.iter().enumerate() {
                if let Some(cell) = coverage.get_mut(x * width + (width - 1 - y)) {
                    *cell = *value;
                }
            }
        }
        Self { width, height, coverage }
    }

    #[must_use]
    pub fn row(&self, y: usize) -> &[u8] {
        let start = y.saturating_mul(self.width);
        self.coverage.get(start..start.saturating_add(self.width)).unwrap_or_default()
    }
}

/// 浮點座標的點（像素）
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vector {
    pub x: f32,
    pub y: f32,
}

impl Vector {
    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    fn lerp(self, other: Self, amount: f32) -> Self {
        Self::new(multiply_add(other.x - self.x, amount, self.x), multiply_add(other.y - self.y, amount, self.y))
    }

    fn distance(self, other: Self) -> f32 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

/// 曲線切成折線時，每段大約的長度（像素）
const SEGMENT_LENGTH: f32 = 2.0;
/// 一條曲線最多切幾段
const MAX_SEGMENTS: usize = 64;

/// 累加器：寬高固定，畫完後 `finish` 成遮罩
#[derive(Debug)]
pub struct Rasterizer {
    width: usize,
    height: usize,
    /// 每列多留一格，邊的面積可能落在最右邊的下一格
    area: Vec<f32>,
    start: Vector,
    current: Vector,
}

impl Rasterizer {
    #[must_use]
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            area: vec![0.0; (width + 2).saturating_mul(height)],
            start: Vector::default(),
            current: Vector::default(),
        }
    }

    pub const fn move_to(&mut self, point: Vector) {
        self.start = point;
        self.current = point;
    }

    pub fn line_to(&mut self, point: Vector) {
        self.edge(self.current, point);
        self.current = point;
    }

    pub fn quad_to(&mut self, control: Vector, point: Vector) {
        let from = self.current;
        let segments = segment_count(from.distance(control) + control.distance(point));
        for step in 1..=segments {
            let amount = f32_from_usize(step) / f32_from_usize(segments);
            self.line_to(from.lerp(control, amount).lerp(control.lerp(point, amount), amount));
        }
    }

    pub fn cubic_to(&mut self, first: Vector, second: Vector, point: Vector) {
        let from = self.current;
        let segments = segment_count(from.distance(first) + first.distance(second) + second.distance(point));
        for step in 1..=segments {
            let amount = f32_from_usize(step) / f32_from_usize(segments);
            let near = from.lerp(first, amount).lerp(first.lerp(second, amount), amount);
            let far = first.lerp(second, amount).lerp(second.lerp(point, amount), amount);
            self.line_to(near.lerp(far, amount));
        }
    }

    pub fn close(&mut self) {
        self.line_to(self.start);
    }

    fn add(&mut self, row: usize, column: i32, value: f32) {
        let stride = self.width + 2;
        let column = index(column).min(stride - 1);
        if let Some(cell) = self.area.get_mut(row * stride + column) {
            *cell += value;
        }
    }

    /// 一條直線邊：逐列算出它在每一格左邊留下的有號面積
    fn edge(&mut self, from: Vector, to: Vector) {
        if (from.y - to.y).abs() <= f32::EPSILON {
            return;
        }
        let (direction, top, bottom) = if from.y < to.y { (1.0, from, to) } else { (-1.0, to, from) };
        let slope = (bottom.x - top.x) / (bottom.y - top.y);
        let first_row = floor(top.y.max(0.0));
        let last_row = ceil(bottom.y).min(i32::try_from(self.height).unwrap_or(i32::MAX));
        let mut x = multiply_add((f32_from_i32(first_row) - top.y).max(0.0), slope, top.x);
        for row in first_row..last_row {
            let row_top = f32_from_i32(row);
            let height = (row_top + 1.0).min(bottom.y) - row_top.max(top.y);
            let next_x = multiply_add(slope, height, x);
            self.span(index(row), x, next_x, height * direction);
            x = next_x;
        }
    }

    /// 一列裡從 `x` 到 `next_x` 的一小段邊，垂直方向佔了 `amount`（含方向）
    fn span(&mut self, row: usize, x: f32, next_x: f32, amount: f32) {
        let (left, right) = if x < next_x { (x.max(0.0), next_x.max(0.0)) } else { (next_x.max(0.0), x.max(0.0)) };
        let left_cell = floor(left);
        let right_cell = ceil(right);
        if right_cell <= left_cell + 1 {
            // 整段落在同一格：面積依邊在格子裡的平均位置分給這格與下一格
            let middle = f32::midpoint(left, right) - f32_from_i32(left_cell);
            self.add(row, left_cell, amount * (1.0 - middle));
            self.add(row, left_cell + 1, amount * middle);
            return;
        }
        // 跨好幾格：第一格與最後一格是三角形，中間每格分到一樣多
        let inverse_width = 1.0 / (right - left);
        let left_fraction = left - f32_from_i32(left_cell);
        let first = 0.5 * inverse_width * (1.0 - left_fraction) * (1.0 - left_fraction);
        let right_fraction = right - f32_from_i32(right_cell) + 1.0;
        let last = 0.5 * inverse_width * right_fraction * right_fraction;
        self.add(row, left_cell, amount * first);
        if right_cell == left_cell + 2 {
            self.add(row, left_cell + 1, amount * (1.0 - first - last));
        } else {
            let second = inverse_width * (1.5 - left_fraction);
            self.add(row, left_cell + 1, amount * (second - first));
            for column in left_cell + 2..right_cell - 1 {
                self.add(row, column, amount * inverse_width);
            }
            let before_last = multiply_add(f32_from_i32(right_cell - left_cell - 3), inverse_width, second);
            self.add(row, right_cell - 1, amount * (1.0 - before_last - last));
        }
        self.add(row, right_cell, amount * last);
    }

    /// 逐列累計面積，得到覆蓋率
    #[must_use]
    pub fn finish(self) -> Mask {
        let stride = self.width + 2;
        let mut coverage = Vec::with_capacity(self.width * self.height);
        for row in self.area.chunks(stride) {
            let mut sum = 0.0;
            for cell in row.iter().take(self.width) {
                sum += cell;
                coverage.push(byte(sum.abs().min(1.0) * 255.0));
            }
        }
        Mask { width: self.width, height: self.height, coverage }
    }
}

fn segment_count(length: f32) -> usize {
    index(ceil(length / SEGMENT_LENGTH)).clamp(1, MAX_SEGMENTS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rectangle(rasterizer: &mut Rasterizer, left: f32, top: f32, right: f32, bottom: f32) {
        rasterizer.move_to(Vector::new(left, top));
        rasterizer.line_to(Vector::new(right, top));
        rasterizer.line_to(Vector::new(right, bottom));
        rasterizer.line_to(Vector::new(left, bottom));
        rasterizer.close();
    }

    #[test]
    fn a_pixel_aligned_square_covers_exactly_its_pixels() {
        let mut rasterizer = Rasterizer::new(4, 4);
        rectangle(&mut rasterizer, 1.0, 1.0, 3.0, 3.0);
        let mask = rasterizer.finish();
        assert_eq!(mask.row(0), [0, 0, 0, 0]);
        assert_eq!(mask.row(1), [0, 255, 255, 0]);
        assert_eq!(mask.row(2), [0, 255, 255, 0]);
    }

    #[test]
    fn half_covered_pixels_are_half_gray() {
        let mut rasterizer = Rasterizer::new(2, 1);
        rectangle(&mut rasterizer, 0.5, 0.0, 2.0, 1.0);
        assert_eq!(rasterizer.finish().coverage, [128, 255]);
    }

    #[test]
    fn a_reversed_inner_contour_cuts_a_hole() {
        let mut rasterizer = Rasterizer::new(5, 5);
        rectangle(&mut rasterizer, 0.0, 0.0, 5.0, 5.0);
        rectangle(&mut rasterizer, 4.0, 1.0, 1.0, 4.0);
        let mask = rasterizer.finish();
        assert_eq!(mask.row(2), [255, 0, 0, 0, 255]);
    }

    #[test]
    fn a_slanted_edge_shares_coverage_between_cells() {
        let mut rasterizer = Rasterizer::new(4, 1);
        rasterizer.move_to(Vector::new(0.0, 0.0));
        rasterizer.line_to(Vector::new(4.0, 0.0));
        rasterizer.line_to(Vector::new(0.0, 1.0));
        rasterizer.close();
        let mask = rasterizer.finish();
        let total: u32 = mask.coverage.iter().map(|value| u32::from(*value)).sum();
        assert!((f64::from(total) - 510.0).abs() < 4.0, "三角形面積是 2 個像素：{:?}", mask.coverage);
        assert!(mask.coverage.windows(2).all(|pair| pair[0] >= pair[1]), "越往右蓋得越少：{:?}", mask.coverage);
    }
}
