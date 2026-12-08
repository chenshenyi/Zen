//! 手寫筆跡：`<資料目錄>/ink/<識別碼>.json`，每頁一串筆畫。座標與粗細都以頁面寬高的比例存，
//! 換方向、換大小重畫仍在同一個位置。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::base::numeric::multiply_add;
use crate::base::storage::write_atomically;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Stroke {
    /// 粗細（頁寬的比例）
    pub width: f32,
    /// 點（頁寬、頁高的比例）
    pub points: Vec<[f32; 2]>,
}

impl Stroke {
    /// 有沒有任何一段離 `point` 不到 `radius`（都是頁面比例；y 先乘上 `aspect` 換成跟 x 同單位）
    #[must_use]
    pub fn touches(&self, point: [f32; 2], radius: f32, aspect: f32) -> bool {
        let scaled = |[x, y]: [f32; 2]| [x, y * aspect];
        let target = scaled(point);
        let reach = multiply_add(self.width, 0.5, radius);
        let mut points = self.points.iter().map(|stored| scaled(*stored));
        let Some(mut previous) = points.next() else { return false };
        if distance_to_segment(target, previous, previous) <= reach {
            return true;
        }
        points.any(|next| {
            let near = distance_to_segment(target, previous, next) <= reach;
            previous = next;
            near
        })
    }
}

/// 點到線段的距離
#[must_use]
pub fn distance_to_segment([x, y]: [f32; 2], [ax, ay]: [f32; 2], [bx, by]: [f32; 2]) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let length = dx.hypot(dy);
    let along = if length > f32::EPSILON {
        (multiply_add(x - ax, dx, (y - ay) * dy) / (length * length)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (x - multiply_add(dx, along, ax)).hypot(y - multiply_add(dy, along, ay))
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Ink {
    /// 頁（從 0 開始）→ 筆畫
    pub pages: BTreeMap<u32, Vec<Stroke>>,
}

fn path(data: &Path, id: &str) -> PathBuf {
    data.join("ink").join(format!("{id}.json"))
}

impl Ink {
    #[must_use]
    pub fn load(data: &Path, id: &str) -> Self {
        fs::read(path(data, id)).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    /// # Errors
    /// 寫入失敗時回傳原因
    pub fn save(&self, data: &Path, id: &str) -> Result<(), String> {
        let bytes = serde_json::to_vec(self).map_err(|error| error.to_string())?;
        write_atomically(&path(data, id), &bytes)
    }

    #[must_use]
    pub fn strokes(&self, page: u32) -> &[Stroke] {
        self.pages.get(&page).map_or(&[], Vec::as_slice)
    }

    pub fn add(&mut self, page: u32, stroke: Stroke) {
        if !stroke.points.is_empty() {
            self.pages.entry(page).or_default().push(stroke);
        }
    }

    /// 擦掉碰到 `point` 的筆畫，回傳有沒有擦到
    pub fn erase(&mut self, page: u32, point: [f32; 2], radius: f32, aspect: f32) -> bool {
        let Some(strokes) = self.pages.get_mut(&page) else { return false };
        let before = strokes.len();
        strokes.retain(|stroke| !stroke.touches(point, radius, aspect));
        let erased = strokes.len() != before;
        if strokes.is_empty() {
            self.pages.remove(&page);
        }
        erased
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strokes_round_trip_and_the_eraser_removes_only_what_it_touches() {
        let data = tempfile::tempdir().unwrap();
        let mut ink = Ink::default();
        ink.add(2, Stroke { width: 0.004, points: vec![[0.1, 0.1], [0.3, 0.1]] });
        ink.add(2, Stroke { width: 0.004, points: vec![[0.1, 0.8], [0.3, 0.8]] });
        ink.add(2, Stroke { width: 0.004, points: Vec::new() });
        ink.save(data.path(), "book").unwrap();
        let mut loaded = Ink::load(data.path(), "book");
        assert_eq!(loaded, ink);
        assert_eq!(loaded.strokes(2).len(), 2, "空筆畫不存");
        assert!(!loaded.erase(2, [0.9, 0.9], 0.02, 1.5));
        assert!(loaded.erase(2, [0.2, 0.105], 0.02, 1.5), "擦中間的線段");
        assert_eq!(loaded.strokes(2).len(), 1);
        assert!(loaded.erase(2, [0.2, 0.8], 0.02, 1.5));
        assert!(loaded.pages.is_empty(), "沒有筆畫的頁拿掉");
    }
}
