//! 套件文件（OPF）：書名、作者、檔案清單（manifest）、閱讀順序（spine）；
//! 目錄讀 EPUB 3 的 nav 文件，沒有時讀 EPUB 2 的 NCX。

use std::collections::HashMap;
use std::str;

use crate::document::markup::{Token, local_name, tokens};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Item {
    pub path: String,
    pub media_type: String,
    pub properties: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Package {
    pub title: String,
    pub authors: Vec<String>,
    /// 識別碼 → 檔案
    pub manifest: HashMap<String, Item>,
    /// 依閱讀順序的識別碼
    pub spine: Vec<String>,
    /// NCX 的識別碼
    pub ncx: Option<String>,
    /// `<meta name="cover">` 指到的識別碼
    pub cover: Option<String>,
    /// Zen 文字 EPUB 的版本（`zen:profile`，例如 `text 1`；見 `docs/epub.md`）
    pub profile: Option<String>,
    /// `zen:chars`：manifest 識別碼 → 那個檔的字數
    pub chars: HashMap<String, u32>,
}

/// 文字 EPUB 的版本（`docs/epub.md`）
pub const TEXT_PROFILE: &str = "text 1";

/// 把 `href`（相對於 `base` 資料夾、URL 編碼）轉成 ZIP 裡的路徑；回傳路徑與 `#` 後面的錨點
#[must_use]
pub fn resolve(base: &str, href: &str) -> (String, Option<String>) {
    let (target, anchor) = match href.split_once('#') {
        Some((target, anchor)) => (target, Some(percent_decode(anchor))),
        None => (href, None),
    };
    let mut parts: Vec<&str> =
        if target.starts_with('/') { Vec::new() } else { base.split('/').filter(|part| !part.is_empty()).collect() };
    let decoded = percent_decode(target);
    for part in decoded.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    (parts.join("/"), anchor)
}

/// 路徑的資料夾部分（不含結尾的「/」）
#[must_use]
pub fn directory(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(directory, _)| directory)
}

fn percent_decode(text: &str) -> String {
    if !text.contains('%') {
        return text.to_owned();
    }
    let bytes = text.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        let hex = bytes.get(at + 1..at + 3).and_then(|pair| u8::from_str_radix(str::from_utf8(pair).ok()?, 16).ok());
        if let (b'%', Some(value)) = (byte, hex) {
            output.push(value);
            at += 3;
        } else {
            output.push(*byte);
            at += 1;
        }
    }
    String::from_utf8_lossy(&output).into_owned()
}

/// `container.xml` 指到的套件文件路徑
#[must_use]
pub fn rootfile(container: &str) -> Option<String> {
    tokens(container).iter().find_map(|token| match token {
        Token::Start { name, .. } if local_name(name) == "rootfile" => token.attribute("full-path").map(str::to_owned),
        Token::Start { .. } | Token::End { .. } | Token::Text(_) => None,
    })
}

/// 開始收集有 `property` 的 `<meta>`：(property, refines, 內容)
fn meta_start(token: &Token) -> Option<(String, Option<String>, String)> {
    let property = token.attribute("property")?;
    let refines = token.attribute("refines").map(|target| target.trim_start_matches('#').to_owned());
    Some((property.to_owned(), refines, String::new()))
}

/// Zen 文字 EPUB 的 `<meta>`：`zen:profile` 與 `refines` 指到檔案的 `zen:chars`
fn zen_meta(package: &mut Package, (property, refines, value): (String, Option<String>, String)) {
    match (property.as_str(), refines) {
        ("zen:profile", None) => package.profile = Some(value.trim().to_owned()),
        ("zen:chars", Some(target)) => {
            if let Ok(count) = value.trim().parse() {
                package.chars.insert(target, count);
            }
        }
        _ => {}
    }
}

/// 解析套件文件；`path` 是它在 ZIP 裡的路徑（相對路徑以它的資料夾為準）
#[must_use]
pub fn parse(source: &str, path: &str) -> Package {
    let base = directory(path);
    let mut package = Package::default();
    let mut collecting: Option<(&str, String)> = None;
    // 收集中的 `<meta property>`：(property, refines, 內容)
    let mut meta: Option<(String, Option<String>, String)> = None;
    for token in tokens(source) {
        match &token {
            Token::Start { name, .. } => match local_name(name) {
                field @ ("title" | "creator") if name.contains(':') || name == field => {
                    collecting = Some((if field == "title" { "title" } else { "creator" }, String::new()));
                }
                "item" => {
                    let (Some(id), Some(href)) = (token.attribute("id"), token.attribute("href")) else { continue };
                    let item = Item {
                        path: resolve(base, href).0,
                        media_type: token.attribute("media-type").unwrap_or_default().to_owned(),
                        properties: token.attribute("properties").unwrap_or_default().to_owned(),
                    };
                    package.manifest.insert(id.to_owned(), item);
                }
                "spine" => package.ncx = token.attribute("toc").map(str::to_owned),
                "itemref" => {
                    if let Some(id) = token.attribute("idref").filter(|_| token.attribute("linear") != Some("no")) {
                        package.spine.push(id.to_owned());
                    }
                }
                "meta" if token.attribute("name") == Some("cover") => {
                    package.cover = token.attribute("content").map(str::to_owned);
                }
                "meta" => meta = meta_start(&token),
                _ => {}
            },
            Token::Text(text) => {
                if let Some((_, value)) = collecting.as_mut() {
                    value.push_str(text);
                }
                if let Some((_, _, value)) = meta.as_mut() {
                    value.push_str(text);
                }
            }
            Token::End { name } => {
                if local_name(name) == "meta"
                    && let Some(finished) = meta.take()
                {
                    zen_meta(&mut package, finished);
                }
                if let Some((field, value)) = collecting.take_if(|(field, _)| local_name(name) == *field) {
                    let value = value.trim().to_owned();
                    if field == "title" && package.title.is_empty() {
                        package.title = value;
                    } else if field == "creator" && !value.is_empty() {
                        package.authors.push(value);
                    }
                }
            }
        }
    }
    package
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hrefs_resolve_against_the_package_folder() {
        assert_eq!(
            resolve("OEBPS", "Text/%E7%AC%AC%E4%B8%80.xhtml#p3"),
            ("OEBPS/Text/第一.xhtml".to_owned(), Some("p3".to_owned()))
        );
        assert_eq!(resolve("OEBPS/Text", "../Images/a.jpg").0, "OEBPS/Images/a.jpg");
        assert_eq!(resolve("", "a.xhtml").0, "a.xhtml");
        assert_eq!(directory("OEBPS/content.opf"), "OEBPS");
    }

    #[test]
    fn metadata_manifest_and_spine_are_read() {
        let opf = r#"<package><metadata><dc:title>山海之間</dc:title><dc:creator>甲</dc:creator><dc:creator>乙</dc:creator>
            <meta name="cover" content="cover-img"/></metadata>
            <manifest><item id="c1" href="一.xhtml" media-type="application/xhtml+xml"/>
            <item id="nav" href="nav.xhtml" properties="nav" media-type="application/xhtml+xml"/>
            <item id="cover-img" href="images/封面.jpg" media-type="image/jpeg"/></manifest>
            <spine toc="ncx"><itemref idref="c1"/><itemref idref="nav" linear="no"/></spine></package>"#;
        let package = parse(opf, "OEBPS/content.opf");
        assert_eq!(package.title, "山海之間");
        assert_eq!(package.authors, ["甲", "乙"]);
        assert_eq!(package.spine, ["c1"], "linear=no 的不算在閱讀順序");
        assert_eq!(package.manifest["cover-img"].path, "OEBPS/images/封面.jpg");
        assert_eq!(package.cover.as_deref(), Some("cover-img"));
        assert_eq!(package.ncx.as_deref(), Some("ncx"));
        assert_eq!(package.profile, None);
        let text = r##"<package><metadata><meta property="zen:profile">text 1</meta>
            <meta property="zen:chars">30</meta><meta refines="#c1" property="zen:chars">12</meta></metadata></package>"##;
        let text = parse(text, "OEBPS/content.opf");
        assert_eq!(text.profile.as_deref(), Some(TEXT_PROFILE));
        assert_eq!(text.chars.get("c1"), Some(&12), "只記 refines 指到的");
        assert_eq!(text.chars.len(), 1);
        assert_eq!(
            rootfile(r#"<container><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>"#)
                .as_deref(),
            Some("OEBPS/content.opf")
        );
    }
}
