//! 點擊範圍：畫的時候記下每個可點的矩形，處理手勢時查詢。

use crate::base::geometry::{Point, Rect};

/// 沒點中任何東西時，往外放寬這麼多再找一次（手指比筆尖粗）
const SLOP: i32 = 24;

#[derive(Debug, Clone)]
pub struct Hits<T> {
    targets: Vec<(Rect, T)>,
}

impl<T> Default for Hits<T> {
    fn default() -> Self {
        Self { targets: Vec::new() }
    }
}

impl<T: Clone> Hits<T> {
    pub fn clear(&mut self) {
        self.targets.clear();
    }

    pub fn push(&mut self, rect: Rect, target: T) {
        self.targets.push((rect, target));
    }

    /// 點到的目標與它的矩形；後畫的優先
    #[must_use]
    pub fn find(&self, point: Point) -> Option<(Rect, T)> {
        let exact = self.targets.iter().rev().find(|(rect, _)| rect.contains(point));
        exact.or_else(|| self.targets.iter().rev().find(|(rect, _)| rect.inset(-SLOP).contains(point))).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_misses_still_hit_but_exact_hits_win() {
        let mut hits = Hits::default();
        hits.push(Rect::new(0, 0, 100, 100), 'a');
        hits.push(Rect::new(110, 0, 200, 100), 'b');
        assert_eq!(hits.find(Point::new(105, 50)).map(|(_, target)| target), Some('b'), "差一點點也算");
        assert_eq!(hits.find(Point::new(50, 50)).map(|(_, target)| target), Some('a'));
        assert_eq!(hits.find(Point::new(500, 500)), None);
    }
}
