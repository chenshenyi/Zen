//! 章節內容：XHTML 轉成一串段落、圖片與分隔線，只看標籤的語意與少數對齊屬性，不套 CSS。
//! 位置以「章內第幾個字元」計（`start`），換字級重新排版後仍指到同一個字。

use std::collections::HashMap;

use super::package::{directory, resolve};
use crate::document::markup::{Token, local_name, tokens};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    /// 標題層級（1～6），0 是內文
    pub heading: u8,
    pub center: bool,
    /// 引文的巢狀層數
    pub quote: u8,
    /// 保留空白與換行
    pub preformatted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// 一段文字；`\n` 是強制換行
    Text {
        style: Style,
        text: String,
        start: u32,
    },
    Image {
        path: String,
        start: u32,
    },
    Rule {
        start: u32,
    },
}

impl Block {
    #[must_use]
    pub const fn start(&self) -> u32 {
        match self {
            Self::Text { start, .. } | Self::Image { start, .. } | Self::Rule { start } => *start,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Content {
    pub blocks: Vec<Block>,
    /// 元素的 id → 字元位置（目錄的錨點）
    pub anchors: HashMap<String, u32>,
    /// 全章的字元數
    pub length: u32,
}

const BLOCKS: [&str; 26] = [
    "p",
    "div",
    "li",
    "blockquote",
    "section",
    "article",
    "body",
    "pre",
    "tr",
    "dt",
    "dd",
    "figure",
    "figcaption",
    "table",
    "ul",
    "ol",
    "header",
    "footer",
    "aside",
    "nav",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
];
/// `<br>` 在收合空白前的記號（原始檔裡的換行只是空白）
const LINE_BREAK: char = '\u{2028}';
/// 裡面的文字不顯示
const HIDDEN: [&str; 4] = ["head", "script", "style", "title"];

fn is_cjk(character: char) -> bool {
    matches!(u32::from(character), 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

fn length(text: &str) -> u32 {
    u32::try_from(text.chars().count()).unwrap_or(u32::MAX)
}

fn centered(token: &Token) -> bool {
    let style = token.attribute("style").unwrap_or_default().replace(' ', "");
    token.attribute("align").is_some_and(|align| align.eq_ignore_ascii_case("center"))
        || style.contains("text-align:center")
        || token.attribute("class").is_some_and(|class| class.split_whitespace().any(|name| name.contains("center")))
}

#[derive(Debug, Default)]
struct Builder {
    content: Content,
    text: String,
    style: Style,
    /// 開著的區塊元素：名稱與進去前的樣式
    stack: Vec<(String, Style)>,
    hidden: usize,
}

impl Builder {
    const fn position(&self) -> u32 {
        self.content.length
    }

    /// 結束目前的段落
    fn flush(&mut self) {
        let text = tidy(&self.text, self.style.preformatted);
        self.text.clear();
        if text.is_empty() {
            return;
        }
        let start = self.position();
        self.content.length = start.saturating_add(length(&text)).saturating_add(1);
        self.content.blocks.push(Block::Text { style: self.style, text, start });
    }

    fn pending_length(&self) -> u32 {
        length(tidy(&self.text, self.style.preformatted).as_str())
    }

    fn start(&mut self, token: &Token, name: &str, closed: bool) {
        if let Some(id) = token.attribute("id") {
            let at = self.position().saturating_add(self.pending_length());
            self.content.anchors.entry(id.to_owned()).or_insert(at);
        }
        if HIDDEN.contains(&name) {
            if !closed {
                self.hidden += 1;
            }
            return;
        }
        match name {
            "br" => self.text.push(LINE_BREAK),
            "img" | "image" => {
                let source = token.attribute("src").or_else(|| token.attribute("href"));
                if let Some(source) = source {
                    self.flush();
                    let start = self.position();
                    self.content.blocks.push(Block::Image { path: source.to_owned(), start });
                    self.content.length = start.saturating_add(1);
                }
            }
            "hr" => {
                self.flush();
                let start = self.position();
                self.content.blocks.push(Block::Rule { start });
                self.content.length = start.saturating_add(1);
            }
            _ if BLOCKS.contains(&name) && !closed => {
                self.flush();
                self.stack.push((name.to_owned(), self.style));
                match name {
                    "blockquote" => self.style.quote = self.style.quote.saturating_add(1),
                    "pre" => self.style.preformatted = true,
                    heading if heading.len() == 2 && heading.starts_with('h') => {
                        self.style.heading = heading.get(1..).and_then(|level| level.parse().ok()).unwrap_or(0);
                    }
                    _ => {}
                }
                if centered(token) {
                    self.style.center = true;
                }
            }
            _ => {}
        }
    }

    fn end(&mut self, name: &str) {
        if HIDDEN.contains(&name) {
            self.hidden = self.hidden.saturating_sub(1);
            return;
        }
        if BLOCKS.contains(&name)
            && let Some(at) = self.stack.iter().rposition(|(open, _)| open == name)
        {
            self.flush();
            if let Some((_, style)) = self.stack.get(at) {
                self.style = *style;
            }
            self.stack.truncate(at);
        }
    }
}

/// 收合空白：連續空白變一個、行首行尾去掉、中日韓字之間的空白拿掉（原始檔斷行留下的）；
/// 空白以外的控制字元（U+0001、歸位這類）畫不出來，直接拿掉
fn tidy(raw: &str, preformatted: bool) -> String {
    if preformatted {
        let kept = raw.chars().filter(|&character| !character.is_control() || matches!(character, '\n' | '\t'));
        return kept.collect::<String>().replace(LINE_BREAK, "\n").trim_matches('\n').to_owned();
    }
    let mut output = String::with_capacity(raw.len());
    let mut pending_space = false;
    for character in raw.chars() {
        if character == LINE_BREAK && !output.is_empty() {
            output.push('\n');
            pending_space = false;
        } else if character.is_ascii_whitespace() {
            pending_space = true;
        } else if !character.is_control() {
            let previous = output.chars().next_back();
            let keep = pending_space
                && previous.is_some_and(|previous| previous != '\n' && !(is_cjk(previous) && is_cjk(character)));
            if keep {
                output.push(' ');
            }
            pending_space = false;
            output.push(character);
        }
    }
    output.trim_end_matches('\n').to_owned()
}

/// 解析一章；圖片路徑換成 ZIP 裡的路徑（相對於這章的資料夾）
#[must_use]
pub fn parse(source: &str, path: &str) -> Content {
    let mut builder = Builder::default();
    for token in tokens(source) {
        match &token {
            Token::Start { name, closed, .. } => builder.start(&token, local_name(name), *closed),
            Token::End { name } => builder.end(local_name(name)),
            Token::Text(text) => {
                if builder.hidden == 0 {
                    builder.text.push_str(text);
                }
            }
        }
    }
    builder.flush();
    let base = directory(path);
    for block in &mut builder.content.blocks {
        if let Block::Image { path: image, .. } = block {
            *image = resolve(base, image).0;
        }
    }
    builder.content
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(content: &Content) -> Vec<(&str, u32)> {
        content
            .blocks
            .iter()
            .filter_map(|block| match block {
                Block::Text { text, start, .. } => Some((text.as_str(), *start)),
                Block::Image { .. } | Block::Rule { .. } => None,
            })
            .collect()
    }

    #[test]
    fn paragraphs_headings_and_positions() {
        let source = "<html><head><title>不顯示</title><style>p{}</style></head><body>\n<h1 id=\"top\">第一章</h1>\n<p>天色\n漸暗，<b>風</b>起了。</p><p id=\"second\">Hello\n  world<br/>第二行</p><img src=\"../images/a.png\"/></body></html>";
        let content = parse(source, "OEBPS/text/一.xhtml");
        assert_eq!(texts(&content), [("第一章", 0), ("天色漸暗，風起了。", 4), ("Hello world\n第二行", 14)]);
        assert!(matches!(&content.blocks[0], Block::Text { style: Style { heading: 1, .. }, .. }));
        assert_eq!(content.blocks[3], Block::Image { path: "OEBPS/images/a.png".to_owned(), start: 30 });
        assert_eq!(content.anchors["top"], 0);
        assert_eq!(content.anchors["second"], 14);
        assert_eq!(content.length, 31);
    }

    #[test]
    fn control_characters_are_dropped() {
        let content = parse("<p>天\u{1}色\u{7f}漸\u{85}暗</p><pre>甲\u{1}\r\n\t乙</pre>", "a.xhtml");
        assert_eq!(texts(&content), [("天色漸暗", 0), ("甲\n\t乙", 5)]);
    }

    #[test]
    fn quotes_nest_and_centering_ends_with_its_block() {
        let source = "<blockquote><p>引文</p></blockquote><p style=\"text-align: center\">置中</p><p>一般</p>";
        let content = parse(source, "a.xhtml");
        let styles: Vec<Style> = content
            .blocks
            .iter()
            .filter_map(|block| if let Block::Text { style, .. } = block { Some(*style) } else { None })
            .collect();
        assert_eq!(styles[0].quote, 1);
        assert!(styles[1].center && styles[1].quote == 0);
        assert!(!styles[2].center);
    }
}
