//! EPUB：打開 ZIP、讀套件文件與目錄；章節內容由 `content` 轉成段落。

pub mod content;
pub mod package;
pub mod toc;

use std::path::Path;

use crate::document::zip::Archive;
pub use toc::Entry as TocEntry;

/// 閱讀順序裡的一份文件
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    pub path: String,
    /// 解開後的大小（位元組），用來估計全書進度
    pub size: usize,
    /// 文字 EPUB 的 `zen:chars`（這個檔的字數）
    pub chars: Option<u32>,
}

#[derive(Debug)]
pub struct Epub {
    archive: Archive,
    pub title: String,
    pub author: String,
    pub chapters: Vec<Chapter>,
    pub toc: Vec<TocEntry>,
    pub cover: Option<String>,
    /// Zen 的文字 EPUB（`zen:profile` = `text 1`，`docs/epub.md`）：目錄沒指到的檔接著前一個排
    pub text: bool,
}

impl Epub {
    /// # Errors
    /// 讀不到檔案、不是 ZIP 或找不到套件文件時回傳原因
    pub fn open(path: &Path) -> Result<Self, String> {
        Self::from_archive(Archive::open(path)?)
    }

    /// # Errors
    /// 找不到套件文件時回傳原因
    pub fn from_archive(archive: Archive) -> Result<Self, String> {
        let container = archive.read_text("META-INF/container.xml")?;
        let opf_path = package::rootfile(&container).ok_or("container.xml 沒有指到套件文件")?;
        let package = package::parse(&archive.read_text(&opf_path)?, &opf_path);
        let chapters: Vec<Chapter> = package
            .spine
            .iter()
            .filter_map(|id| Some((id, package.manifest.get(id)?)))
            .filter(|(_, item)| archive.contains(&item.path))
            .map(|(id, item)| Chapter {
                path: item.path.clone(),
                size: archive.size(&item.path).unwrap_or(0),
                chars: package.chars.get(id).copied(),
            })
            .collect();
        if chapters.is_empty() {
            return Err("EPUB 的閱讀順序裡沒有文件".to_owned());
        }
        let nav =
            package.manifest.values().find(|item| item.properties.split_whitespace().any(|property| property == "nav"));
        let mut toc = nav
            .and_then(|item| Some(toc::from_nav(&archive.read_text(&item.path).ok()?, &item.path)))
            .unwrap_or_default();
        if toc.is_empty() {
            let ncx = package
                .ncx
                .as_ref()
                .and_then(|id| package.manifest.get(id))
                .or_else(|| package.manifest.values().find(|item| item.media_type == "application/x-dtbncx+xml"));
            toc = ncx
                .and_then(|item| Some(toc::from_ncx(&archive.read_text(&item.path).ok()?, &item.path)))
                .unwrap_or_default();
        }
        let cover = package
            .manifest
            .values()
            .find(|item| item.properties.split_whitespace().any(|property| property == "cover-image"))
            .or_else(|| package.cover.as_ref().and_then(|id| package.manifest.get(id)))
            .map(|item| item.path.clone());
        let text = package.profile.as_deref() == Some(package::TEXT_PROFILE)
            && chapters.iter().all(|chapter| chapter.chars.is_some());
        Ok(Self { archive, title: package.title, author: package.authors.join("、"), chapters, toc, cover, text })
    }

    /// 章節（或圖片等）原始內容
    ///
    /// # Errors
    /// 讀不到時回傳原因
    pub fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        self.archive.read(path)
    }

    /// # Errors
    /// 讀不到時回傳原因
    pub fn read_text(&self, path: &str) -> Result<String, String> {
        self.archive.read_text(path)
    }

    /// 一段一段連著排的範圍：每段的第一個檔在閱讀順序裡的位置（遞增，第一個是 0）。
    /// 一般 EPUB 每個檔自己一段；文字 EPUB 的一段是目錄指到的檔加上後面目錄沒指到的（同一章的延續）
    #[must_use]
    pub fn sections(&self) -> Vec<usize> {
        if !self.text {
            return (0..self.chapters.len()).collect();
        }
        let mut starts: Vec<usize> = self.toc.iter().filter_map(|entry| self.chapter_of(&entry.path)).collect();
        starts.push(0);
        starts.sort_unstable();
        starts.dedup();
        starts
    }

    /// 路徑在閱讀順序裡的位置
    #[must_use]
    pub fn chapter_of(&self, path: &str) -> Option<usize> {
        self.chapters.iter().position(|chapter| chapter.path == path)
    }
}

/// 測試用：組一本 EPUB（`chapters` 是檔名與 XHTML 內容）
#[cfg(test)]
#[must_use]
pub fn sample(title: &str, chapters: &[(&str, &str)]) -> Vec<u8> {
    use crate::document::zip::build;
    let manifest = chapters
        .iter()
        .enumerate()
        .map(|(position, (name, _))| {
            format!(r#"<item id="c{position}" href="{name}" media-type="application/xhtml+xml"/>"#)
        })
        .collect::<Vec<_>>()
        .concat();
    let spine =
        (0..chapters.len()).map(|position| format!(r#"<itemref idref="c{position}"/>"#)).collect::<Vec<_>>().concat();
    let opf = format!(
        r#"<?xml version="1.0"?><package><metadata><dc:title>{title}</dc:title><dc:creator>測試作者</dc:creator></metadata><manifest>{manifest}</manifest><spine>{spine}</spine></package>"#
    );
    let container = r#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#;
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("mimetype".to_owned(), b"application/epub+zip".to_vec()),
        ("META-INF/container.xml".to_owned(), container.as_bytes().to_vec()),
        ("OEBPS/content.opf".to_owned(), opf.into_bytes()),
    ];
    files.extend(chapters.iter().map(|(name, body)| (format!("OEBPS/{name}"), body.as_bytes().to_vec())));
    let borrowed: Vec<(&str, &[u8])> = files.iter().map(|(name, bytes)| (name.as_str(), bytes.as_slice())).collect();
    build(&borrowed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minimal_epub_opens() {
        let bytes = sample("測試書", &[("一.xhtml", "<p>甲</p>"), ("二.xhtml", "<p>乙</p>")]);
        let epub = Epub::from_archive(Archive::from_bytes(bytes).unwrap()).unwrap();
        assert_eq!((epub.title.as_str(), epub.author.as_str()), ("測試書", "測試作者"));
        assert_eq!(epub.chapters.len(), 2);
        assert_eq!(epub.chapter_of("OEBPS/二.xhtml"), Some(1));
        assert_eq!(epub.read_text("OEBPS/一.xhtml").unwrap(), "<p>甲</p>");
        assert_eq!(epub.toc, []);
    }
}
