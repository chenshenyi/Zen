//! 演出清單：`<資料目錄>/setlist.json`，由 Zen Management 寫、Zen 只讀。分成幾個場次，場次分成節，每一節依曲序列出書。
//! 第 1 版只有場次，讀進來當作每場一個沒有名稱的節。
//! 格式見 `docs/formats.md`「setlist.json」。

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::Book;

pub const FILE_NAME: &str = "setlist.json";
/// 這版 Zen 讀得懂的最新格式
pub const VERSION: u32 = 2;

/// 清單裡的一首：識別碼對不到時用檔案路徑
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub id: String,
    #[serde(default)]
    pub file: String,
}

/// 一節；第 1 版的場次也長這樣
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Section {
    /// 可以是空的
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub books: Vec<Piece>,
}

/// 一個場次
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Concert {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub sections: Vec<Section>,
}

impl Concert {
    /// 整場依曲序的每一首
    pub fn pieces(&self) -> impl Iterator<Item = &Piece> {
        self.sections.iter().flat_map(|section| &section.books)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Setlist {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub concerts: Vec<Concert>,
}

/// 第 1 版的檔案
#[derive(Deserialize)]
struct Flat {
    #[serde(default)]
    sections: Vec<Section>,
}

impl Setlist {
    /// 讀清單；沒有檔案、讀不懂或版本比這版新時當作空的
    #[must_use]
    pub fn load(data: &Path) -> Self {
        let Ok(bytes) = fs::read(data.join(FILE_NAME)) else { return Self::default() };
        Self::parse(&bytes).unwrap_or_default()
    }

    fn parse(bytes: &[u8]) -> Option<Self> {
        let mut list: Self = serde_json::from_slice(bytes).ok().filter(|list: &Self| list.version <= VERSION)?;
        if list.version < VERSION {
            let flat: Flat = serde_json::from_slice(bytes).ok()?;
            list.concerts = flat
                .sections
                .into_iter()
                .map(|Section { name, books }| Concert { name, sections: vec![Section { name: String::new(), books }] })
                .collect();
        }
        Some(list)
    }

    /// 換成書庫裡現在的識別碼；找不到的書不列
    #[must_use]
    pub fn resolved(mut self, books: &[Book]) -> Self {
        for section in self.concerts.iter_mut().flat_map(|concert| &mut concert.sections) {
            section.books = section
                .books
                .iter()
                .filter_map(|piece| {
                    let found = books
                        .iter()
                        .find(|book| book.id == piece.id)
                        .or_else(|| books.iter().find(|book| book.path == piece.file))?;
                    Some(Piece { id: found.id.clone(), file: found.path.clone() })
                })
                .collect();
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::data::library::Kind;

    #[test]
    fn pieces_keep_their_order_and_missing_books_are_skipped() {
        let folder = tempfile::tempdir().unwrap();
        let text = r#"{"version": 1, "sections": [{"name": "第一場", "books": [
            {"id": "b", "file": "b.pdf"}, {"id": "舊的", "file": "a.pdf"}, {"id": "沒有", "file": "沒有.pdf"},
            {"id": "b", "file": "b.pdf"}]}]}"#;
        fs::write(folder.path().join(FILE_NAME), text).unwrap();
        let book = |id: &str| Book {
            id: id.to_owned(),
            path: format!("{id}.pdf"),
            kind: Kind::Pdf,
            added: 0,
            values: BTreeMap::new(),
        };
        let list = Setlist::load(folder.path()).resolved(&[book("a"), book("b")]);
        let ids: Vec<&str> = list.concerts[0].pieces().map(|piece| piece.id.as_str()).collect();
        assert_eq!(ids, ["b", "a", "b"], "識別碼對不到時用路徑；同一首可以排兩次");
        let split = r#"{"version": 2, "concerts": [{"name": "一", "sections": [
            {"name": "上", "books": [{"id": "a"}]}, {"name": "下", "books": [{"id": "b"}]}]}]}"#;
        fs::write(folder.path().join(FILE_NAME), split).unwrap();
        let divided = Setlist::load(folder.path());
        let names: Vec<&str> = divided.concerts[0].sections.iter().map(|section| section.name.as_str()).collect();
        assert_eq!(names, ["上", "下"]);
        assert_eq!(divided.concerts[0].pieces().count(), 2);
        fs::write(folder.path().join(FILE_NAME), r#"{"version": 9, "concerts": [{}]}"#).unwrap();
        assert_eq!(Setlist::load(folder.path()), Setlist::default());
    }
}
