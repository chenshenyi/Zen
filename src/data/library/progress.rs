//! 閱讀進度：`<資料目錄>/progress/<識別碼>.json`，每本書一個檔，翻頁後存檔只寫這一個小檔。

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::base::numeric::byte;
use crate::base::storage::write_atomically;

const DIRECTORY: &str = "progress";

/// 書裡的位置
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "type")]
pub enum Position {
    /// PDF 的頁（從 0 開始）
    Page { page: u32 },
    /// EPUB：書脊（spine）的第幾份文件，與文件內第幾個字元（排版前的文字，換字級也對得上）
    Text { chapter: u32, offset: u32 },
}

/// 跳轉標記：在 `from` 這頁的頁尾顯示 `name`，點了跳到 `to`（讀譜時的反覆、D.S. 等）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct Jump {
    pub from: Position,
    pub to: Position,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Progress {
    pub position: Option<Position>,
    /// 讀到全書的比例（0～1），書庫顯示用
    pub fraction: f32,
    /// 最後一次打開的時間（Unix 秒）
    pub opened: u64,
    pub finished: bool,
    pub bookmarks: Vec<Position>,
    pub jumps: Vec<Jump>,
}

fn path(data: &Path, id: &str) -> PathBuf {
    data.join(DIRECTORY).join(format!("{id}.json"))
}

impl Progress {
    #[must_use]
    pub fn load(data: &Path, id: &str) -> Option<Self> {
        serde_json::from_slice(&fs::read(path(data, id)).ok()?).ok()
    }

    /// # Errors
    /// 寫入失敗時回傳原因
    pub fn save(&self, data: &Path, id: &str) -> Result<(), String> {
        let bytes = serde_json::to_vec(self).map_err(|error| error.to_string())?;
        write_atomically(&path(data, id), &bytes)
    }

    /// 進度的百分比（0～100，無條件捨去）
    #[must_use]
    pub fn percent(&self) -> u8 {
        byte((self.fraction.clamp(0.0, 1.0) * 100.0).floor())
    }

    /// 切換這個位置的書籤，回傳切換後是否有書籤
    pub fn toggle_bookmark(&mut self, position: Position) -> bool {
        if let Some(index) = self.bookmarks.iter().position(|mark| *mark == position) {
            self.bookmarks.remove(index);
            false
        } else {
            self.bookmarks.push(position);
            self.bookmarks.sort_unstable();
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_round_trips_and_bookmarks_stay_sorted() {
        let data = tempfile::tempdir().unwrap();
        let mut progress = Progress { fraction: 0.428, opened: 7, ..Progress::default() };
        assert!(progress.toggle_bookmark(Position::Text { chapter: 3, offset: 10 }));
        assert!(progress.toggle_bookmark(Position::Text { chapter: 1, offset: 99 }));
        assert_eq!(progress.bookmarks[0], Position::Text { chapter: 1, offset: 99 });
        assert!(!progress.toggle_bookmark(Position::Text { chapter: 3, offset: 10 }), "再按一次取消");
        let (from, to) = (Position::Page { page: 4 }, Position::Page { page: 1 });
        progress.jumps.push(Jump { from, to, name: "反覆".to_owned() });
        progress.save(data.path(), "abc").unwrap();
        assert_eq!(Progress::load(data.path(), "abc"), Some(progress.clone()));
        assert_eq!(progress.percent(), 42);
        assert_eq!(Progress::load(data.path(), "missing"), None);
    }
}
