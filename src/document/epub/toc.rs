//! 目錄：EPUB 3 的 nav 文件（`<nav epub:type="toc">` 裡的巢狀 `<ol>`）或 EPUB 2 的 NCX（巢狀 `<navPoint>`）。

use super::package::{directory, resolve};
use crate::document::markup::{Token, local_name, tokens};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub title: String,
    /// ZIP 裡的檔案路徑
    pub path: String,
    pub anchor: Option<String>,
    /// 層級，最外層是 0
    pub depth: usize,
}

fn finish(entries: &mut Vec<Entry>, pending: Option<(String, Option<String>, String, usize)>) {
    if let Some((path, anchor, title, depth)) = pending {
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        if !title.is_empty() {
            entries.push(Entry { title, path, anchor, depth });
        }
    }
}

/// EPUB 3 nav 文件
#[must_use]
pub fn from_nav(source: &str, path: &str) -> Vec<Entry> {
    let base = directory(path);
    let mut entries = Vec::new();
    let mut in_toc = false;
    let mut nav_depth = 0_usize;
    let mut lists = 0_usize;
    let mut link: Option<(String, Option<String>, String, usize)> = None;
    for token in tokens(source) {
        match &token {
            Token::Start { name, .. } if name == "nav" => {
                nav_depth += 1;
                in_toc = in_toc
                    || token.attribute("type").is_none_or(|kind| kind.split_whitespace().any(|kind| kind == "toc"));
            }
            Token::End { name } if name == "nav" => {
                nav_depth = nav_depth.saturating_sub(1);
                if nav_depth == 0 && !entries.is_empty() {
                    break;
                }
                in_toc = false;
            }
            _ if !in_toc => {}
            Token::Start { name, .. } if name == "ol" => lists += 1,
            Token::End { name } if name == "ol" => lists = lists.saturating_sub(1),
            Token::Start { name, .. } if name == "a" => {
                let (target, anchor) = resolve(base, token.attribute("href").unwrap_or_default());
                link = Some((target, anchor, String::new(), lists.saturating_sub(1)));
            }
            Token::End { name } if name == "a" => finish(&mut entries, link.take()),
            Token::Text(text) => {
                if let Some(link) = link.as_mut() {
                    link.2.push_str(text);
                }
            }
            Token::Start { .. } | Token::End { .. } => {}
        }
    }
    entries
}

/// EPUB 2 NCX
#[must_use]
pub fn from_ncx(source: &str, path: &str) -> Vec<Entry> {
    let base = directory(path);
    let mut entries = Vec::new();
    let mut depth = 0_usize;
    let mut in_label = false;
    let mut point: Option<(String, Option<String>, String, usize)> = None;
    for token in tokens(source) {
        match &token {
            Token::Start { name, .. } => match local_name(name) {
                "navpoint" => {
                    finish(&mut entries, point.take());
                    point = Some((String::new(), None, String::new(), depth));
                    depth += 1;
                }
                "text" => in_label = true,
                "content" => {
                    if let Some(point) = point.as_mut() {
                        let (target, anchor) = resolve(base, token.attribute("src").unwrap_or_default());
                        (point.0, point.1) = (target, anchor);
                    }
                }
                _ => {}
            },
            Token::End { name } => match local_name(name) {
                "navpoint" => {
                    finish(&mut entries, point.take());
                    depth = depth.saturating_sub(1);
                }
                "text" => in_label = false,
                _ => {}
            },
            Token::Text(text) => {
                if let Some(point) = point.as_mut().filter(|_| in_label) {
                    point.2.push_str(text);
                }
            }
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_nav_lists_become_depths() {
        let nav = r#"<html><body><nav epub:type="landmarks"><ol><li><a href="x.xhtml">不是目錄</a></li></ol></nav>
            <nav epub:type="toc"><ol><li><a href="Text/一.xhtml">第一部</a><ol><li><a href="Text/一.xhtml#s2">第 二 章</a></li></ol></li>
            <li><a href="Text/二.xhtml">後記</a></li></ol></nav></body></html>"#;
        let entries = from_nav(nav, "OEBPS/nav.xhtml");
        let summary: Vec<(&str, usize)> = entries.iter().map(|entry| (entry.title.as_str(), entry.depth)).collect();
        assert_eq!(summary, [("第一部", 0), ("第 二 章", 1), ("後記", 0)]);
        assert_eq!(entries[1].path, "OEBPS/Text/一.xhtml");
        assert_eq!(entries[1].anchor.as_deref(), Some("s2"));
    }

    #[test]
    fn ncx_nav_points_nest() {
        let ncx = r#"<ncx><navMap><navPoint id="a"><navLabel><text>序</text></navLabel><content src="a.xhtml"/>
            <navPoint id="b"><navLabel><text>小節</text></navLabel><content src="a.xhtml#b"/></navPoint></navPoint>
            <navPoint id="c"><navLabel><text>正文</text></navLabel><content src="c.xhtml"/></navPoint></navMap></ncx>"#;
        let entries = from_ncx(ncx, "toc.ncx");
        let summary: Vec<(&str, usize)> = entries.iter().map(|entry| (entry.title.as_str(), entry.depth)).collect();
        assert_eq!(summary, [("序", 0), ("小節", 1), ("正文", 0)]);
    }
}
