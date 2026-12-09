//! 書目：`<資料目錄>/library.json`，由 Zen Management 寫、Zen 只讀。欄位全部由使用者定義
//! （名稱、文字／數字／標籤、怎麼顯示），每本書記各欄位的值。格式見 `docs/formats.md`「library.json」。
//! 第 1 版用 `multiple` 表示能不能有好幾個值，讀進來時轉成第 2 版的型別（`Raw`）。

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::base::log::warn;

pub const FILE_NAME: &str = "library.json";
/// 這版 Zen 讀得懂的最新格式
pub const VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldType {
    /// 單一文字
    #[default]
    Text,
    /// 單一數字（排序照大小）
    Number,
    /// 標籤：可以有好幾個文字值（例如書櫃、作者）
    Tag,
}

/// 書庫一列怎麼顯示這個欄位
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Show {
    /// 當書名（大字）；有好幾個時用第一個有值的
    Title,
    /// 書名下面的小字
    Detail,
    /// 不顯示（仍可排序、篩選）
    #[default]
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    #[serde(default, rename = "type")]
    pub kind: FieldType,
    #[serde(default)]
    pub show: Show,
    /// 能不能用來篩選（書名、ISBN 這種每本都不同的欄位不列在篩選裡；預設可以）
    #[serde(default = "yes")]
    pub filter: bool,
}

const fn yes() -> bool {
    true
}

/// 欄位的一個值
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Number(f64),
    Text(String),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(number) => write!(f, "{number}"),
            Self::Text(text) => f.write_str(text),
        }
    }
}

/// 一本書的紀錄
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// 書檔內容算出的識別碼（`identity`）
    pub id: String,
    /// 相對於書檔資料夾，以「/」分隔
    pub file: String,
    /// 加入書庫的時間（Unix 秒）
    #[serde(default)]
    pub added: u64,
    /// 欄位名稱 → 值（單一值的欄位最多一個）
    #[serde(default)]
    pub values: BTreeMap<String, Vec<Value>>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Catalog {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub fields: Vec<Field>,
    #[serde(default)]
    pub books: Vec<Entry>,
}

impl Catalog {
    /// 讀書目；沒有檔案是空的書目，讀不懂（格式錯、版本比這版新）時警告並當作空的
    #[must_use]
    pub fn load(data: &Path) -> Self {
        let path = data.join(FILE_NAME);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return Self::default(),
            Err(error) => {
                warn(&format!("讀不到 {}：{error}", path.display()));
                return Self::default();
            }
        };
        match serde_json::from_slice::<Raw>(&bytes) {
            Ok(raw) if raw.version > VERSION => {
                warn(&format!("{} 是較新的格式（第 {} 版），請更新 Zen", path.display(), raw.version));
                Self::default()
            }
            Ok(raw) => raw.into_current(),
            Err(error) => {
                warn(&format!("{} 格式錯誤：{error}", path.display()));
                Self::default()
            }
        }
    }

    #[must_use]
    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|field| field.name == name)
    }
}

/// 檔案裡的欄位：第 1 版多一個 `multiple`
#[derive(Deserialize)]
struct RawField {
    name: String,
    #[serde(default, rename = "type")]
    kind: FieldType,
    #[serde(default)]
    multiple: bool,
    #[serde(default)]
    show: Show,
    #[serde(default = "yes")]
    filter: bool,
}

/// 檔案原樣（第 1 或第 2 版）
#[derive(Deserialize)]
struct Raw {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    fields: Vec<RawField>,
    #[serde(default)]
    books: Vec<Entry>,
}

impl Raw {
    /// 轉成第 2 版：第 1 版可多個的文字、數字欄位都變成標籤，數字值照顯示的寫法變成文字
    fn into_current(self) -> Catalog {
        let mut books = self.books;
        let fields = self
            .fields
            .into_iter()
            .map(|raw| {
                let kind = if self.version < 2 && raw.multiple { FieldType::Tag } else { raw.kind };
                if kind == FieldType::Tag && raw.kind == FieldType::Number {
                    for values in books.iter_mut().filter_map(|book| book.values.get_mut(&raw.name)) {
                        for value in values.iter_mut() {
                            *value = Value::Text(value.to_string());
                        }
                    }
                }
                Field { name: raw.name, kind, show: raw.show, filter: raw.filter }
            })
            .collect();
        Catalog { version: VERSION, fields, books }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(text: &str) -> Catalog {
        let temporary = tempfile::tempdir().unwrap();
        fs::write(temporary.path().join(FILE_NAME), text).unwrap();
        Catalog::load(temporary.path())
    }

    #[test]
    fn reads_version_2_and_tolerates_missing_parts() {
        let catalog = load(
            r#"{"version": 2,
                "fields": [{"name": "書名", "show": "title"},
                           {"name": "書櫃", "type": "tag", "filter": false},
                           {"name": "集數", "type": "number", "show": "detail"}],
                "books": [{"id": "0123456789abcdef", "file": "小說/甲.epub", "added": 5,
                           "values": {"書名": ["甲"], "書櫃": ["小說", "長篇"], "集數": [2]}},
                          {"id": "fedcba9876543210", "file": "乙.pdf"}]}"#,
        );
        assert_eq!(catalog.version, VERSION);
        let kinds: Vec<_> = catalog.fields.iter().map(|field| (field.kind, field.show, field.filter)).collect();
        assert_eq!(
            kinds,
            [
                (FieldType::Text, Show::Title, true),
                (FieldType::Tag, Show::None, false),
                (FieldType::Number, Show::Detail, true)
            ]
        );
        assert_eq!(catalog.books[0].values["集數"], [Value::Number(2.0)]);
        assert_eq!(catalog.books[0].values["書櫃"][1].to_string(), "長篇");
        assert!(catalog.books[1].values.is_empty());
    }

    #[test]
    fn version_1_maps_multiple_fields_to_tags() {
        let catalog = load(
            r#"{"version": 1,
                "fields": [{"name": "書名", "type": "text", "multiple": false, "show": "title"},
                           {"name": "作者", "type": "text", "multiple": true, "show": "detail", "filter": false},
                           {"name": "集數", "type": "number"},
                           {"name": "年份", "type": "number", "multiple": true}],
                "books": [{"id": "0123456789abcdef", "file": "甲.epub",
                           "values": {"作者": ["甲", "乙"], "集數": [3], "年份": [2020, 2.5]}}]}"#,
        );
        assert_eq!(catalog.version, VERSION);
        let kinds: Vec<_> = catalog.fields.iter().map(|field| (field.kind, field.show, field.filter)).collect();
        assert_eq!(
            kinds,
            [
                (FieldType::Text, Show::Title, true),
                (FieldType::Tag, Show::Detail, false),
                (FieldType::Number, Show::None, true),
                (FieldType::Tag, Show::None, true)
            ]
        );
        let values = &catalog.books[0].values;
        assert_eq!(values["集數"], [Value::Number(3.0)]);
        assert_eq!(values["年份"], [Value::Text("2020".to_owned()), Value::Text("2.5".to_owned())], "數字照顯示的寫法");
        let written = serde_json::to_string(&catalog).unwrap();
        assert!(written.contains(r#""version":2"#) && !written.contains("multiple"), "寫出去是第 2 版");
    }

    #[test]
    fn missing_broken_or_newer_files_are_empty() {
        let temporary = tempfile::tempdir().unwrap();
        assert_eq!(Catalog::load(temporary.path()), Catalog::default());
        fs::write(temporary.path().join(FILE_NAME), "不是 JSON").unwrap();
        assert_eq!(Catalog::load(temporary.path()), Catalog::default());
        fs::write(temporary.path().join(FILE_NAME), r#"{"version": 3, "fields": [{"name": "x"}]}"#).unwrap();
        assert_eq!(Catalog::load(temporary.path()), Catalog::default(), "比第 2 版新的不讀");
    }
}
