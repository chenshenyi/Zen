//! 書庫：找出書庫資料夾裡的 EPUB 與 PDF，記下書名、作者等資料（`<資料目錄>/library.json`），
//! 檔案沒變（路徑、大小、修改時間相同）就沿用上次讀到的資料，不重新打開書檔。

pub mod identity;
pub mod progress;
pub mod scan;

use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::base::storage::write_atomically;
use crate::data::settings::SortKey;
pub use progress::{Position, Progress};

pub const INDEX_FILE: &str = "library.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Epub,
    Pdf,
}

impl Kind {
    #[must_use]
    pub fn from_path(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        match extension.as_str() {
            "epub" | "kepub" => Some(Self::Epub),
            "pdf" => Some(Self::Pdf),
            _ => None,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Epub => "EPUB",
            Self::Pdf => "PDF",
        }
    }
}

/// 書庫裡的一本書
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Book {
    /// 由檔案內容算出的識別碼（`identity`）：搬移、改名後閱讀進度仍對得上
    pub id: String,
    /// 相對於書庫資料夾，以「/」分隔
    pub path: String,
    pub kind: Kind,
    pub title: String,
    #[serde(default)]
    pub author: String,
    pub size: u64,
    /// 檔案的修改時間（Unix 秒）
    pub modified: u64,
    /// 第一次出現在書庫的時間（Unix 秒）
    pub added: u64,
}

/// 書庫：書的清單與每本書的閱讀進度
#[derive(Debug, Clone, Default)]
pub struct Library {
    pub root: PathBuf,
    pub books: Vec<Book>,
    pub progress: HashMap<String, Progress>,
}

impl Library {
    /// 讀上次的清單，再對照書庫資料夾更新
    #[must_use]
    pub fn load(root: &Path, data: &Path, now: u64) -> Self {
        let previous: Vec<Book> = fs::read(data.join(INDEX_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let books = scan::refresh(root, &previous, now);
        let progress =
            books.iter().filter_map(|book| Some((book.id.clone(), Progress::load(data, &book.id)?))).collect();
        Self { root: root.to_path_buf(), books, progress }
    }

    /// # Errors
    /// 寫入失敗時回傳原因
    pub fn save_index(&self, data: &Path) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(&self.books).map_err(|error| error.to_string())?;
        write_atomically(&data.join(INDEX_FILE), &bytes)
    }

    #[must_use]
    pub fn book(&self, id: &str) -> Option<&Book> {
        self.books.iter().find(|book| book.id == id)
    }

    #[must_use]
    pub fn absolute_path(&self, book: &Book) -> PathBuf {
        self.root.join(&book.path)
    }

    /// 依 `key` 排序後的書
    #[must_use]
    pub fn sorted(&self, key: SortKey) -> Vec<&Book> {
        let mut books: Vec<&Book> = self.books.iter().collect();
        let opened = |book: &Book| self.progress.get(&book.id).map_or(0, |progress| progress.opened);
        match key {
            SortKey::Recent => books.sort_by(|first, second| {
                opened(second).cmp(&opened(first)).then_with(|| second.added.cmp(&first.added))
            }),
            SortKey::Title => books.sort_by(|first, second| first.title.cmp(&second.title)),
            SortKey::Author => books
                .sort_by(|first, second| first.author.cmp(&second.author).then_with(|| first.title.cmp(&second.title))),
            SortKey::Added => books.sort_by_key(|book| Reverse(book.added)),
        }
        books
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(id: &str, title: &str, author: &str, added: u64) -> Book {
        Book {
            id: id.to_owned(),
            path: format!("{title}.epub"),
            kind: Kind::Epub,
            title: title.to_owned(),
            author: author.to_owned(),
            size: 1,
            modified: 1,
            added,
        }
    }

    #[test]
    fn recent_puts_opened_books_first_then_new_arrivals() {
        let mut library = Library {
            books: vec![book("a", "甲", "乙", 1), book("b", "丙", "丁", 3), book("c", "戊", "乙", 2)],
            ..Library::default()
        };
        library.progress.insert("a".to_owned(), Progress { opened: 10, ..Progress::default() });
        let order = |key| library.sorted(key).iter().map(|book| book.id.as_str()).collect::<Vec<_>>();
        assert_eq!(order(SortKey::Recent), ["a", "b", "c"]);
        assert_eq!(order(SortKey::Added), ["b", "c", "a"]);
        assert_eq!(order(SortKey::Author), ["b", "c", "a"], "依字碼：丁 < 乙；作者相同時依書名（戊 < 甲）");
    }

    #[test]
    fn kinds_come_from_the_extension() {
        assert_eq!(Kind::from_path(Path::new("書/小說.EPUB")), Some(Kind::Epub));
        assert_eq!(Kind::from_path(Path::new("a.kepub")), Some(Kind::Epub));
        assert_eq!(Kind::from_path(Path::new("a.pdf")), Some(Kind::Pdf));
        assert_eq!(Kind::from_path(Path::new("a.txt")), None);
    }
}
