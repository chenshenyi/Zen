//! 書名與作者：EPUB 讀套件文件（OPF）的 `dc:title`、`dc:creator`；讀不到時用檔名（去掉副檔名）。

use std::path::Path;

use crate::data::library::Kind;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Description {
    pub title: String,
    pub author: String,
}

/// 目前只用檔名；EPUB 的書名與作者在 EPUB 模組完成後改讀套件文件
#[must_use]
pub fn describe(path: &Path, _kind: Kind) -> Description {
    Description { title: file_title(path), author: String::new() }
}

/// 檔名去掉副檔名
#[must_use]
pub fn file_title(path: &Path) -> String {
    path.file_stem().map_or_else(String::new, |stem| stem.to_string_lossy().into_owned())
}
