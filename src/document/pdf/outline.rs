//! PDF 的大綱（書籤樹，`/Outlines`）當作目錄：每項的標題、層級與跳到的頁。
//! 目的地可以是頁的陣列、`GoTo` 動作，或具名目的地（`/Dests` 字典與 `/Names` 的名稱樹）。

use std::collections::{HashMap, HashSet};

use hayro::hayro_syntax::Pdf;
use hayro::hayro_syntax::object::{Array, Dict, Name, Object, ObjectIdentifier, String as PdfString};

/// 大綱最多讀幾項（壞檔可能有迴圈或極長的串列）
const LIMIT: usize = 5000;
/// 名稱樹最多往下幾層
const NAME_TREE_DEPTH: usize = 16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutlineEntry {
    pub title: String,
    pub depth: usize,
    /// 頁（從 0 開始）
    pub page: usize,
}

/// PDF 的文字字串：UTF-16BE（FE FF 開頭）、UTF-8（EF BB BF 開頭），其餘當 Latin-1（PDFDocEncoding 的常用部分）
#[must_use]
pub fn text(bytes: &[u8]) -> String {
    match bytes {
        [0xFE, 0xFF, rest @ ..] => {
            let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|pair| u16::from_be_bytes(*pair)).collect();
            String::from_utf16_lossy(&units)
        }
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => bytes.iter().map(|byte| char::from(*byte)).collect(),
    }
}

struct Reader<'a> {
    catalog: Dict<'a>,
    pages: HashMap<ObjectIdentifier, usize>,
}

impl<'a> Reader<'a> {
    /// 目的地陣列的第一個元素是頁的參照（有些檔案寫頁碼數字）
    fn page_of_array(&self, array: &Array<'a>) -> Option<usize> {
        let first = array.raw_iter().next()?;
        if let Some(reference) = first.as_obj_ref() {
            return self.pages.get(&reference.into()).copied();
        }
        array.iter::<i32>().next().and_then(|number| usize::try_from(number).ok())
    }

    fn page_of_object(&self, destination: Object<'a>, depth: usize) -> Option<usize> {
        match destination {
            Object::Array(array) => self.page_of_array(&array),
            Object::Dict(dict) => dict.get::<Array<'a>>(b"D").and_then(|array| self.page_of_array(&array)),
            Object::Name(name) => self.named(name.as_ref(), depth),
            Object::String(string) => self.named(string.as_bytes(), depth),
            Object::Null(_) | Object::Boolean(_) | Object::Number(_) | Object::Stream(_) => None,
        }
    }

    /// 具名目的地：先找舊式的 `/Dests` 字典，再找 `/Names` 的 `/Dests` 名稱樹
    fn named(&self, name: &[u8], depth: usize) -> Option<usize> {
        if depth > 1 {
            return None;
        }
        if let Some(found) = self.catalog.get::<Dict<'a>>(b"Dests").and_then(|dests| dests.get::<Object<'a>>(name)) {
            return self.page_of_object(found, depth + 1);
        }
        let tree = self.catalog.get::<Dict<'a>>(b"Names")?.get::<Dict<'a>>(b"Dests")?;
        let found = search_name_tree(&tree, name, 0)?;
        self.page_of_object(found, depth + 1)
    }

    fn destination(&self, item: &Dict<'a>) -> Option<usize> {
        if let Some(destination) = item.get::<Object<'a>>(b"Dest") {
            return self.page_of_object(destination, 0);
        }
        let action = item.get::<Dict<'a>>(b"A")?;
        if action.get::<Name<'a>>(b"S")?.as_ref() != b"GoTo" {
            return None;
        }
        self.page_of_object(action.get::<Object<'a>>(b"D")?, 0)
    }
}

/// 名稱樹：葉的 `/Names` 是 [鍵 值 鍵 值 …]，中間節點的 `/Kids` 往下找
fn search_name_tree<'a>(node: &Dict<'a>, name: &[u8], depth: usize) -> Option<Object<'a>> {
    if depth > NAME_TREE_DEPTH {
        return None;
    }
    if let Some(names) = node.get::<Array<'a>>(b"Names") {
        let mut items = names.iter::<Object<'a>>();
        while let (Some(key), Some(value)) = (items.next(), items.next()) {
            if let Object::String(key) = key
                && key.as_bytes() == name
            {
                return Some(value);
            }
        }
    }
    node.get::<Array<'a>>(b"Kids")?.iter::<Dict<'a>>().find_map(|kid| search_name_tree(&kid, name, depth + 1))
}

/// 讀大綱；沒有大綱、或項目跳不到任何頁時略過那一項
#[must_use]
pub fn outline(pdf: &Pdf) -> Vec<OutlineEntry> {
    let xref = pdf.xref();
    let Some(catalog) = xref.get::<Dict<'_>>(xref.root_id()) else { return Vec::new() };
    let pages =
        pdf.pages().iter().enumerate().filter_map(|(index, page)| Some((page.raw().obj_id()?, index))).collect();
    let reader = Reader { catalog, pages };
    let Some(first) = reader.catalog.get::<Dict<'_>>(b"Outlines").and_then(|root| root.get::<Dict<'_>>(b"First"))
    else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    let mut seen = HashSet::new();
    // 深度優先：堆疊放「接下來要看的項目與它的層級」
    let mut stack = vec![(first, 0)];
    while let Some((item, depth)) = stack.pop() {
        if entries.len() >= LIMIT || item.obj_id().is_some_and(|id| !seen.insert(id)) {
            continue;
        }
        if let Some(page) = reader.destination(&item) {
            let title = item.get::<PdfString<'_>>(b"Title").map_or_else(String::new, |title| text(title.as_bytes()));
            entries.push(OutlineEntry { title: title.trim().to_owned(), depth, page });
        }
        if let Some(next) = item.get::<Dict<'_>>(b"Next") {
            stack.push((next, depth));
        }
        if let Some(child) = item.get::<Dict<'_>>(b"First") {
            stack.push((child, depth + 1));
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::pdf::{assemble, sample};

    #[test]
    fn outlines_follow_page_references_actions_and_named_destinations() {
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R /Outlines 9 0 R /Names << /Dests 13 0 R >> >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R 5 0 R 7 0 R] /Count 3 >>".to_owned(),
        ];
        for page in 0..3 {
            objects.push(format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Contents {} 0 R >>",
                4 + page * 2
            ));
            objects.push("<< /Length 0 >>\nstream\n\nendstream".to_owned());
        }
        objects.extend([
            "<< /Type /Outlines /First 10 0 R /Last 12 0 R >>".to_owned(),
            "<< /Title (Intro) /Parent 9 0 R /Next 12 0 R /First 11 0 R /Dest [3 0 R /Fit] >>".to_owned(),
            "<< /Title <FEFF7B2C4E00> /Parent 10 0 R /A << /S /GoTo /D [5 0 R /XYZ 0 0 0] >> >>".to_owned(),
            // 壞檔：Next 繞回第一項，不能無限迴圈
            "<< /Title (Named) /Parent 9 0 R /Prev 10 0 R /Next 10 0 R /Dest (end) >>".to_owned(),
            "<< /Names [(end) [7 0 R /Fit]] >>".to_owned(),
        ]);
        let pdf = Pdf::new(assemble(&objects)).unwrap();
        let found: Vec<(String, usize, usize)> =
            outline(&pdf).into_iter().map(|entry| (entry.title, entry.depth, entry.page)).collect();
        assert_eq!(found, [("Intro".to_owned(), 0, 0), ("第一".to_owned(), 1, 1), ("Named".to_owned(), 0, 2)]);
    }

    #[test]
    fn text_strings_decode_by_their_marker() {
        assert_eq!(text(&[0xFE, 0xFF, 0x8B, 0x1B]), "講");
        assert_eq!(text(&[0xEF, 0xBB, 0xBF, 0xE4, 0xB8, 0x80]), "一");
        assert_eq!(text(b"Caf\xe9"), "Café");
        assert_eq!(outline(&Pdf::new(sample(1)).unwrap()), []);
    }
}
