//! 書庫：書檔資料夾裡的 EPUB 與 PDF，加上 Zen Management 寫的書目（`catalog`，各書的自訂欄位）與閱讀進度。
//! 書目裡沒有的書照樣列出（用檔名）；書目裡有、資料夾裡找不到的書不列。

pub mod catalog;
pub mod identity;
pub mod order;
pub mod progress;
pub mod scan;
pub mod setlist;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use catalog::{Catalog, Field, FieldType, Show, Value};
pub use progress::{Jump, Position, Progress};
pub use setlist::Setlist;

use crate::data::paths::Paths;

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
#[derive(Debug, Clone, PartialEq)]
pub struct Book {
    /// 由檔案內容算出的識別碼（`identity`）：搬移、改名後閱讀進度仍對得上
    pub id: String,
    /// 相對於書檔資料夾，以「/」分隔
    pub path: String,
    pub kind: Kind,
    /// 加入書庫的時間（Unix 秒）；書目裡沒有時用檔案的修改時間
    pub added: u64,
    /// 自訂欄位的值
    pub values: BTreeMap<String, Vec<Value>>,
}

impl Book {
    /// 檔名去掉資料夾與副檔名
    #[must_use]
    pub fn file_title(&self) -> &str {
        let name = self.path.rsplit('/').next().unwrap_or(&self.path);
        name.rsplit_once('.').map_or(name, |(stem, _)| stem)
    }

    /// 某個欄位的值
    #[must_use]
    pub fn values(&self, field: &str) -> &[Value] {
        self.values.get(field).map_or(&[], Vec::as_slice)
    }
}

/// 書庫：欄位定義、書、每本書的閱讀進度
#[derive(Debug, Clone, Default)]
pub struct Library {
    /// 書檔資料夾
    pub root: PathBuf,
    pub fields: Vec<Field>,
    pub books: Vec<Book>,
    pub progress: HashMap<String, Progress>,
    /// 演出清單（識別碼已對到 `books`）
    pub setlist: Setlist,
}

impl Library {
    /// 找書檔、讀書目與閱讀進度
    #[must_use]
    pub fn load(paths: &Paths) -> Self {
        let catalog = Catalog::load(&paths.data);
        let books = scan::scan(&paths.books, &paths.cache)
            .into_iter()
            .filter_map(|file| {
                let kind = Kind::from_path(Path::new(&file.path))?;
                let entry = catalog
                    .books
                    .iter()
                    .find(|entry| entry.id == file.id)
                    .or_else(|| catalog.books.iter().find(|entry| entry.file == file.path));
                Some(Book {
                    id: file.id,
                    path: file.path,
                    kind,
                    added: entry.map_or(file.modified, |entry| entry.added),
                    values: entry.map_or_else(BTreeMap::new, |entry| entry.values.clone()),
                })
            })
            .collect::<Vec<_>>();
        let progress =
            books.iter().filter_map(|book| Some((book.id.clone(), Progress::load(&paths.data, &book.id)?))).collect();
        let setlist = Setlist::load(&paths.data).resolved(&books);
        Self { root: paths.books.clone(), fields: catalog.fields, books, progress, setlist }
    }

    #[must_use]
    pub fn book(&self, id: &str) -> Option<&Book> {
        self.books.iter().find(|book| book.id == id)
    }

    #[must_use]
    pub fn absolute_path(&self, book: &Book) -> PathBuf {
        self.root.join(&book.path)
    }

    /// 顯示的書名：第一個「當書名」且有值的欄位，都沒有時用檔名
    #[must_use]
    pub fn title(&self, book: &Book) -> String {
        self.fields
            .iter()
            .filter(|field| field.show == Show::Title)
            .map(|field| join(book.values(&field.name)))
            .find(|text| !text.is_empty())
            .unwrap_or_else(|| book.file_title().to_owned())
    }

    /// 書名下面的小字：「顯示在下方」的欄位，最後是格式
    #[must_use]
    pub fn detail(&self, book: &Book) -> String {
        let mut parts: Vec<String> = self
            .fields
            .iter()
            .filter(|field| field.show == Show::Detail)
            .map(|field| join(book.values(&field.name)))
            .filter(|text| !text.is_empty())
            .collect();
        parts.push(book.kind.label().to_owned());
        parts.join("　·　")
    }
}

/// 一個欄位的值接成一串（多個值用「、」）
fn join(values: &[Value]) -> String {
    values.iter().map(ToString::to_string).collect::<Vec<_>>().join("、")
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn books_take_values_from_the_catalog_by_identity_or_file_name() {
        let temporary = tempfile::tempdir().unwrap();
        let paths = Paths::under(temporary.path());
        paths.create();
        fs::create_dir_all(paths.books.join("小說")).unwrap();
        fs::write(paths.books.join("小說/甲.epub"), b"first").unwrap();
        fs::write(paths.books.join("乙.pdf"), b"second").unwrap();
        fs::write(paths.books.join("丙.pdf"), b"third").unwrap();
        let first = identity::of_file(&paths.books.join("小說/甲.epub"), 5).unwrap();
        let catalog = format!(
            r#"{{"version": 2,
                "fields": [{{"name": "書名", "show": "title"}}, {{"name": "作者", "type": "tag", "show": "detail"}}],
                "books": [{{"id": "{first}", "file": "舊的路徑.epub", "added": 7,
                            "values": {{"書名": ["甲書"], "作者": ["甲", "乙"]}}}},
                           {{"id": "不對的識別碼", "file": "乙.pdf", "values": {{"書名": ["乙書"]}}}},
                           {{"id": "不在資料夾裡", "file": "丁.pdf"}}]}}"#
        );
        fs::write(paths.data.join(catalog::FILE_NAME), catalog).unwrap();
        let library = Library::load(&paths);
        let titles: Vec<String> = library.books.iter().map(|book| library.title(book)).collect();
        assert_eq!(titles, ["丙", "乙書", "甲書"], "依路徑排；書目裡沒有的用檔名，找不到檔的不列");
        let first_book = library.book(&first).unwrap();
        assert_eq!(first_book.added, 7);
        assert_eq!(library.detail(first_book), "甲、乙　·　EPUB");
        assert_eq!(library.detail(&library.books[0]), "PDF");
    }

    #[test]
    fn kinds_come_from_the_extension() {
        assert_eq!(Kind::from_path(Path::new("書/小說.EPUB")), Some(Kind::Epub));
        assert_eq!(Kind::from_path(Path::new("a.kepub")), Some(Kind::Epub));
        assert_eq!(Kind::from_path(Path::new("a.pdf")), Some(Kind::Pdf));
        assert_eq!(Kind::from_path(Path::new("a.txt")), None);
    }
}
