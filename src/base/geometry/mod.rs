//! 畫面座標：點與矩形（像素，原點在左上，x 向右、y 向下）。

use crate::base::numeric::quotient;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    #[must_use]
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// 兩點距離的平方
    #[must_use]
    pub fn distance_squared(self, other: Self) -> i64 {
        let dx = i64::from(self.x) - i64::from(other.x);
        let dy = i64::from(self.y) - i64::from(other.y);
        dx * dx + dy * dy
    }
}

/// 矩形：左上含、右下不含；寬或高為 0（或負）時是空的
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    #[must_use]
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self { left, top, right, bottom }
    }

    /// 從左上角與寬高建立
    #[must_use]
    pub const fn sized(left: i32, top: i32, width: i32, height: i32) -> Self {
        Self { left, top, right: left + width, bottom: top + height }
    }

    #[must_use]
    pub const fn width(self) -> i32 {
        self.right - self.left
    }

    #[must_use]
    pub const fn height(self) -> i32 {
        self.bottom - self.top
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    #[must_use]
    pub const fn contains(self, point: Point) -> bool {
        point.x >= self.left && point.x < self.right && point.y >= self.top && point.y < self.bottom
    }

    #[must_use]
    pub const fn center(self) -> Point {
        Point::new(self.left + quotient(self.width(), 2), self.top + quotient(self.height(), 2))
    }

    /// 交集；沒有重疊時回傳 None
    #[must_use]
    pub fn intersection(self, other: Self) -> Option<Self> {
        let rect = Self::new(
            self.left.max(other.left),
            self.top.max(other.top),
            self.right.min(other.right),
            self.bottom.min(other.bottom),
        );
        (!rect.is_empty()).then_some(rect)
    }

    /// 包住兩者的最小矩形；空的矩形不算
    #[must_use]
    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Self::new(
            self.left.min(other.left),
            self.top.min(other.top),
            self.right.max(other.right),
            self.bottom.max(other.bottom),
        )
    }

    /// 四邊各往內縮 `amount`（負數是往外擴）
    #[must_use]
    pub const fn inset(self, amount: i32) -> Self {
        Self::new(self.left + amount, self.top + amount, self.right - amount, self.bottom - amount)
    }

    /// 左右各往內縮 `amount`
    #[must_use]
    pub const fn inset_horizontal(self, amount: i32) -> Self {
        Self::new(self.left + amount, self.top, self.right - amount, self.bottom)
    }

    /// 上方高度 `height` 的一條，與剩下的部分
    #[must_use]
    pub fn split_top(self, height: i32) -> (Self, Self) {
        let cut = (self.top + height).min(self.bottom);
        (Self::new(self.left, self.top, self.right, cut), Self::new(self.left, cut, self.right, self.bottom))
    }

    /// 下方高度 `height` 的一條，與剩下的部分（剩下的在前）
    #[must_use]
    pub fn split_bottom(self, height: i32) -> (Self, Self) {
        let cut = (self.bottom - height).max(self.top);
        (Self::new(self.left, self.top, self.right, cut), Self::new(self.left, cut, self.right, self.bottom))
    }

    /// 左方寬度 `width` 的一條，與剩下的部分
    #[must_use]
    pub fn split_left(self, width: i32) -> (Self, Self) {
        let cut = (self.left + width).min(self.right);
        (Self::new(self.left, self.top, cut, self.bottom), Self::new(cut, self.top, self.right, self.bottom))
    }

    /// 右方寬度 `width` 的一條，與剩下的部分（剩下的在前）
    #[must_use]
    pub fn split_right(self, width: i32) -> (Self, Self) {
        let cut = (self.right - width).max(self.left);
        (Self::new(self.left, self.top, cut, self.bottom), Self::new(cut, self.top, self.right, self.bottom))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intersection_and_union_ignore_empty_rectangles() {
        let first = Rect::new(0, 0, 10, 10);
        let second = Rect::new(5, 5, 20, 20);
        assert_eq!(first.intersection(second), Some(Rect::new(5, 5, 10, 10)));
        assert_eq!(first.intersection(Rect::new(10, 0, 20, 10)), None, "只碰到邊不算重疊");
        assert_eq!(first.union(second), Rect::new(0, 0, 20, 20));
        assert_eq!(Rect::default().union(second), second);
    }

    #[test]
    fn splitting_never_goes_past_the_edges() {
        let rect = Rect::new(0, 0, 100, 50);
        assert_eq!(rect.split_top(80), (rect, Rect::new(0, 50, 100, 50)));
        assert_eq!(rect.split_right(30), (Rect::new(0, 0, 70, 50), Rect::new(70, 0, 100, 50)));
        assert!(rect.contains(Point::new(99, 49)));
        assert!(!rect.contains(Point::new(100, 0)), "右下不含");
    }
}
