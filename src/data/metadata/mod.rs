//! 書名與作者：EPUB 讀套件文件（OPF）的 `dc:title`、`dc:creator`；讀不到時用檔名（去掉副檔名）。
//! PDF 目前用檔名。

use std::path::Path;

use crate::data::library::Kind;
use crate::document::epub::Epub;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Description {
    pub title: String,
    pub author: String,
}

#[must_use]
pub fn describe(path: &Path, kind: Kind) -> Description {
    let fallback = || Description { title: file_title(path), author: String::new() };
    match kind {
        Kind::Epub => Epub::open(path).map_or_else(
            |_error| fallback(),
            |epub| Description {
                title: if epub.title.is_empty() { file_title(path) } else { epub.title },
                author: epub.author,
            },
        ),
        Kind::Pdf => fallback(),
    }
}

/// 檔名去掉副檔名
#[must_use]
pub fn file_title(path: &Path) -> String {
    path.file_stem().map_or_else(String::new, |stem| stem.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::document::epub::sample;

    #[test]
    fn epub_titles_come_from_the_package_and_broken_files_fall_back_to_the_name() {
        let folder = tempfile::tempdir().unwrap();
        let good = folder.path().join("檔名.epub");
        fs::write(&good, sample("真正的書名", &[("一.xhtml", "<p>甲</p>")])).unwrap();
        assert_eq!(
            describe(&good, Kind::Epub),
            Description { title: "真正的書名".to_owned(), author: "測試作者".to_owned() }
        );
        let broken = folder.path().join("壞掉.epub");
        fs::write(&broken, b"not a zip").unwrap();
        assert_eq!(describe(&broken, Kind::Epub).title, "壞掉");
    }
}
