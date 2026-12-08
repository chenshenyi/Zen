//! 合成的書庫：模擬器與截圖用的書都在這裡產生，內文是自己寫的，不放任何真實的書。

mod epub;
mod pdf;

use std::fs;
use std::path::Path;

/// 小說：書名、作者
const NOVELS: [(&str, &str); 8] = [
    ("南方的河", "林予安"),
    ("冬日旅行手記", "許遠"),
    ("山海之間", "陳青禾"),
    ("海邊的工作室", "周以寧"),
    ("霧中的燈塔", "許遠"),
    ("星圖", "Mara Lind"),
    ("長夜漫談", "高靜"),
    ("一本書名非常非常非常長的長篇小說第一部", "林予安"),
];
/// 講義：書名、課程名稱
const NOTES: [(&str, &str); 3] =
    [("線性代數講義", "向量與矩陣"), ("統計學入門", "抽樣與估計"), ("程式設計筆記", "型別與函式")];

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::write(path, bytes).map_err(|error| format!("寫不了 {}：{error}", path.display()))
}

/// 在 `folder` 建一個書庫：`小說/` 放 EPUB、`講義/` 放 PDF
///
/// # Errors
/// 建不了資料夾或寫不了檔案時回傳原因
pub fn write_library(folder: &Path) -> Result<(), String> {
    let (novels, notes) = (folder.join("小說"), folder.join("講義"));
    for path in [&novels, &notes] {
        fs::create_dir_all(path).map_err(|error| format!("建不了 {}：{error}", path.display()))?;
    }
    for (title, author) in NOVELS {
        write(&novels.join(format!("{title}.epub")), &epub::book(title, author)?)?;
    }
    for (title, course) in NOTES {
        write(&notes.join(format!("{title}.pdf")), &pdf::lectures(course))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::epub::Epub;
    use crate::document::pdf::PdfFile;
    use crate::document::pdf::outline::outline;
    use crate::document::zip::Archive;

    #[test]
    fn the_sample_library_opens() {
        let folder = tempfile::tempdir().unwrap();
        write_library(folder.path()).unwrap();
        let path = folder.path().join("小說").join("南方的河.epub");
        let epub = Epub::from_archive(Archive::from_bytes(fs::read(&path).unwrap()).unwrap()).unwrap();
        assert_eq!((epub.title.as_str(), epub.author.as_str()), ("南方的河", "林予安"));
        assert_eq!(epub.chapters.len(), 3);
        let notes = folder.path().join("講義").join("統計學入門.pdf");
        let file = PdfFile::open(&notes, Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
        let pdf = file.document().unwrap();
        assert_eq!(pdf.pages().len(), 4);
        let outline = outline(&pdf);
        assert_eq!((outline.len(), outline[3].page, outline[3].title.as_str()), (4, 3, "第四講　抽樣與估計"));
    }
}
