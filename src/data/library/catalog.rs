//! 書目：`<資料目錄>/library.json`，由 Zen Management 寫、Zen 只讀。欄位全部由使用者定義
//! （名稱、文字或數字、能不能多個值、怎麼顯示），每本書記各欄位的值。格式見 `docs/formats.md`「library.json」。

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::base::log::warn;

pub const FILE_NAME: &str = "library.json";
/// 這版 Zen 讀得懂的最新格式
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldType {
    #[default]
    Text,
    Number,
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
    /// 可以有好幾個值（例如書櫃、作者）
    #[serde(default)]
    pub multiple: bool,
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

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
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
        match serde_json::from_slice::<Self>(&bytes) {
            Ok(catalog) if catalog.version > VERSION => {
                warn(&format!("{} 是較新的格式（第 {} 版），請更新 Zen", path.display(), catalog.version));
                Self::default()
            }
            Ok(catalog) => catalog,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_fields_and_values_and_tolerates_missing_parts() {
        let temporary = tempfile::tempdir().unwrap();
        fs::write(
            temporary.path().join(FILE_NAME),
            r#"{"version": 1,
                "fields": [{"name": "書名", "show": "title"},
                           {"name": "書櫃", "multiple": true},
                           {"name": "集數", "type": "number", "show": "detail"}],
                "books": [{"id": "0123456789abcdef", "file": "小說/甲.epub", "added": 5,
                           "values": {"書名": ["甲"], "書櫃": ["小說", "長篇"], "集數": [2]}},
                          {"id": "fedcba9876543210", "file": "乙.pdf"}]}"#,
        )
        .unwrap();
        let catalog = Catalog::load(temporary.path());
        assert_eq!(catalog.fields.len(), 3);
        assert_eq!(catalog.field("書櫃").map(|field| (field.multiple, field.show)), Some((true, Show::None)));
        assert_eq!(catalog.field("集數").map(|field| field.kind), Some(FieldType::Number));
        assert_eq!(catalog.books[0].values["集數"], [Value::Number(2.0)]);
        assert_eq!(catalog.books[0].values["書櫃"][1].to_string(), "長篇");
        assert!(catalog.books[1].values.is_empty());
    }

    #[test]
    fn missing_broken_or_newer_files_are_empty() {
        let temporary = tempfile::tempdir().unwrap();
        assert_eq!(Catalog::load(temporary.path()), Catalog::default());
        fs::write(temporary.path().join(FILE_NAME), "不是 JSON").unwrap();
        assert_eq!(Catalog::load(temporary.path()), Catalog::default());
        fs::write(temporary.path().join(FILE_NAME), r#"{"version": 99, "fields": [{"name": "x"}]}"#).unwrap();
        assert_eq!(Catalog::load(temporary.path()), Catalog::default());
    }
}
