//! 合成的書庫：模擬器與截圖用的書都在這裡產生，內文是自己寫的，不放任何真實的書。
//! 照 Zen 的資料夾配置（`Paths::under`）寫書檔，再寫一份書目（書名、作者、書櫃三個自訂欄位）。

mod epub;
mod pdf;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::base::storage::write_atomically;
use crate::data::library::catalog::{self, Catalog, Entry, Field, FieldType, Show, VERSION, Value};
use crate::data::library::{identity, setlist};
use crate::data::paths::Paths;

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

/// 加入書庫的時間（全部相同，書單依路徑排）
const ADDED: u64 = 1_800_000_000;

fn field(name: &str, kind: FieldType, show: Show) -> Field {
    Field { name: name.to_owned(), kind, show, filter: true }
}

/// 寫一本書，並在書目加一筆
fn add(paths: &Paths, file: &str, bytes: &[u8], values: &[(&str, &str)], books: &mut Vec<Entry>) -> Result<(), String> {
    let path = paths.books.join(file);
    write(&path, bytes)?;
    let size = u64::try_from(bytes.len()).map_err(|error| error.to_string())?;
    let mut map: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for (name, value) in values {
        map.entry((*name).to_owned()).or_default().push(Value::Text((*value).to_owned()));
    }
    books.push(Entry { id: identity::of_file(&path, size)?, file: file.to_owned(), added: ADDED, values: map });
    Ok(())
}

/// 在 `root` 照 Zen 的資料夾配置建一個書庫：`小說/` 放 EPUB、`講義/` 放 PDF，加上書目
///
/// # Errors
/// 建不了資料夾或寫不了檔案時回傳原因
pub fn write_library(root: &Path) -> Result<(), String> {
    let paths = Paths::under(root);
    for folder in [paths.books.join("小說"), paths.books.join("講義")] {
        fs::create_dir_all(&folder).map_err(|error| format!("建不了 {}：{error}", folder.display()))?;
    }
    let mut books = Vec::new();
    for (position, (title, author)) in NOVELS.into_iter().enumerate() {
        let bytes = epub::book(title, author)?;
        let mut values = vec![("書名", title), ("作者", author), ("書櫃", "小說")];
        if position % 3 == 0 {
            values.push(("書櫃", "長篇"));
        }
        add(&paths, &format!("小說/{title}.epub"), &bytes, &values, &mut books)?;
    }
    for (title, course) in NOTES {
        let values = [("書名", title), ("書櫃", "講義")];
        add(&paths, &format!("講義/{title}.pdf"), &pdf::lectures(course), &values, &mut books)?;
    }
    let catalog = Catalog {
        version: VERSION,
        fields: vec![
            field("書名", FieldType::Text, Show::Title),
            field("作者", FieldType::Tag, Show::Detail),
            field("書櫃", FieldType::Tag, Show::None),
        ],
        books,
    };
    let bytes = serde_json::to_vec_pretty(&catalog).map_err(|error| error.to_string())?;
    write_atomically(&paths.data.join(catalog::FILE_NAME), &bytes)?;
    write_setlist(&paths, &catalog.books)
}

/// 兩場演出：講義當樂譜；第一場分兩節
fn write_setlist(paths: &Paths, books: &[Entry]) -> Result<(), String> {
    let section = |name: &str, titles: &[&str]| setlist::Section {
        name: name.to_owned(),
        books: titles
            .iter()
            .filter_map(|title| books.iter().find(|book| book.file == format!("講義/{title}.pdf")))
            .map(|book| setlist::Piece { id: book.id.clone(), file: book.file.clone() })
            .collect(),
    };
    let concert = |name: &str, sections| setlist::Concert { name: name.to_owned(), sections };
    let list = setlist::Setlist {
        version: setlist::VERSION,
        concerts: vec![
            concert("第一場", vec![section("上半場", &["統計學入門"]), section("下半場", &["線性代數講義"])]),
            concert("第二場", vec![section("", &["程式設計筆記"])]),
        ],
    };
    let bytes = serde_json::to_vec_pretty(&list).map_err(|error| error.to_string())?;
    write_atomically(&paths.data.join(setlist::FILE_NAME), &bytes)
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
        let books = Paths::under(folder.path()).books;
        let catalog = Catalog::load(&Paths::under(folder.path()).data);
        assert_eq!(catalog.books.len(), 11);
        assert_eq!(catalog.books[0].values["書櫃"].len(), 2, "第一本也在「長篇」");
        let path = books.join("小說").join("南方的河.epub");
        let epub = Epub::from_archive(Archive::from_bytes(fs::read(&path).unwrap()).unwrap()).unwrap();
        assert_eq!((epub.title.as_str(), epub.author.as_str()), ("南方的河", "林予安"));
        assert_eq!(epub.chapters.len(), 3);
        let notes = books.join("講義").join("統計學入門.pdf");
        let file = PdfFile::open(&notes, Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
        let pdf = file.document().unwrap();
        assert_eq!(pdf.pages().len(), 4);
        let outline = outline(&pdf);
        assert_eq!((outline.len(), outline[3].page, outline[3].title.as_str()), (4, 3, "第四講　抽樣與估計"));
    }
}
