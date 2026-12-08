//! 寬鬆的 XML／XHTML 斷詞：開始標籤（含屬性）、結束標籤、文字。不驗證結構，
//! 註解、`<!DOCTYPE>`、`<?xml?>` 略過，CDATA 當文字，常見的實體與數字參照會解開。
//! 標籤與屬性名稱轉成小寫；命名空間前綴保留（`dc:title`），`local_name` 取冒號後面。

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    Start { name: String, attributes: Vec<(String, String)>, closed: bool },
    End { name: String },
    Text(String),
}

impl Token {
    /// 開始標籤的屬性值
    #[must_use]
    pub fn attribute(&self, wanted: &str) -> Option<&str> {
        match self {
            Self::Start { attributes, .. } => attributes
                .iter()
                .find(|(name, _)| name == wanted || local_name(name) == wanted)
                .map(|(_, value)| value.as_str()),
            Self::End { .. } | Self::Text(_) => None,
        }
    }
}

/// 名稱冒號後面的部分
#[must_use]
pub fn local_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// 把整份文件切成記號
#[must_use]
pub fn tokens(source: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut rest = source;
    while !rest.is_empty() {
        let Some(open) = rest.find('<') else {
            push_text(&mut tokens, rest);
            break;
        };
        let (text, markup) = rest.split_at(open);
        push_text(&mut tokens, text);
        rest = consume(markup, &mut tokens);
    }
    tokens
}

/// 從 `<` 開始處理一個註解、CDATA 或標籤，回傳後面剩下的部分
fn consume<'a>(markup: &'a str, tokens: &mut Vec<Token>) -> &'a str {
    if markup.starts_with("<!--") {
        let end = markup.find("-->").map_or(markup.len(), |end| end + 3);
        return markup.get(end..).unwrap_or_default();
    }
    if let Some(data) = markup.strip_prefix("<![CDATA[") {
        let end = data.find("]]>").unwrap_or(data.len());
        if let Some(content) = data.get(..end).filter(|content| !content.is_empty()) {
            tokens.push(Token::Text(content.to_owned()));
        }
        return data.get(end + 3..).unwrap_or_default();
    }
    let end = tag_end(markup);
    if let Some(token) = markup.get(1..end).and_then(tag) {
        tokens.push(token);
    }
    markup.get(end + 1..).unwrap_or_default()
}

fn push_text(tokens: &mut Vec<Token>, raw: &str) {
    if !raw.is_empty() {
        tokens.push(Token::Text(decode(raw)));
    }
}

/// 標籤結尾的 `>`（引號裡的不算）
fn tag_end(markup: &str) -> usize {
    let mut quote = None;
    for (at, character) in markup.char_indices() {
        match (quote, character) {
            (None, '"' | '\'') => quote = Some(character),
            (Some(open), _) if open == character => quote = None,
            (None, '>') => return at,
            _ => {}
        }
    }
    markup.len()
}

fn tag(inside: &str) -> Option<Token> {
    if inside.starts_with('!') || inside.starts_with('?') {
        return None;
    }
    if let Some(name) = inside.strip_prefix('/') {
        return Some(Token::End { name: name.trim().to_ascii_lowercase() });
    }
    let closed = inside.ends_with('/');
    let inside = inside.strip_suffix('/').unwrap_or(inside);
    let name_end = inside.find(|character: char| character.is_whitespace()).unwrap_or(inside.len());
    let (name, mut rest) = inside.split_at(name_end);
    let mut attributes = Vec::new();
    loop {
        rest = rest.trim_start();
        let key_end = rest.find(|character: char| character == '=' || character.is_whitespace()).unwrap_or(rest.len());
        if key_end == 0 {
            break;
        }
        let (key, after) = rest.split_at(key_end);
        let after = after.trim_start();
        let Some(value_part) = after.strip_prefix('=') else {
            attributes.push((key.to_ascii_lowercase(), String::new()));
            rest = after;
            continue;
        };
        let value_part = value_part.trim_start();
        let (value, remaining) = if let Some(quote @ ('"' | '\'')) = value_part.chars().next() {
            let body = value_part.get(1..).unwrap_or_default();
            let end = body.find(quote).unwrap_or(body.len());
            (body.get(..end).unwrap_or_default(), body.get(end + 1..).unwrap_or_default())
        } else {
            let end = value_part.find(char::is_whitespace).unwrap_or(value_part.len());
            value_part.split_at(end)
        };
        attributes.push((key.to_ascii_lowercase(), decode(value)));
        rest = remaining;
    }
    Some(Token::Start { name: name.to_ascii_lowercase(), attributes, closed })
}

/// 解開實體與數字參照；不認得的原樣保留
#[must_use]
pub fn decode(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_owned();
    }
    let mut output = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        output.push_str(rest.get(..at).unwrap_or_default());
        let after = rest.get(at + 1..).unwrap_or_default();
        let entity = after.find(';').filter(|end| *end <= 10).and_then(|end| Some((after.get(..end)?, end)));
        if let Some((decoded, end)) = entity.and_then(|(name, end)| Some((character(name)?, end))) {
            output.push(decoded);
            rest = after.get(end + 1..).unwrap_or_default();
        } else {
            output.push('&');
            rest = after;
        }
    }
    output.push_str(rest);
    output
}

fn character(name: &str) -> Option<char> {
    if let Some(number) = name.strip_prefix('#') {
        let value = if let Some(hex) = number.strip_prefix(['x', 'X']) {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            number.parse().ok()?
        };
        return char::from_u32(value);
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "hellip" => '…',
        "mdash" => '—',
        "ndash" => '–',
        "ldquo" => '“',
        "rdquo" => '”',
        "lsquo" => '‘',
        "rsquo" => '’',
        "middot" => '·',
        "copy" => '©',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_attributes_and_text_are_split_out() {
        let found =
            tokens("<?xml version=\"1.0\"?><!-- 註解 --><P class=a id='b>c'>甲&amp;乙<br/>&#x4e00;&#20108;&bogus;</p>");
        assert_eq!(found.len(), 5);
        assert_eq!(found[0].attribute("id"), Some("b>c"), "引號裡的 > 不是標籤結尾");
        assert_eq!(found[0].attribute("class"), Some("a"));
        assert_eq!(found[1], Token::Text("甲&乙".to_owned()));
        assert!(matches!(&found[2], Token::Start { name, closed: true, .. } if name == "br"));
        assert_eq!(found[3], Token::Text("一二&bogus;".to_owned()));
        assert_eq!(found[4], Token::End { name: "p".to_owned() });
    }

    #[test]
    fn namespaces_and_cdata() {
        let found = tokens("<dc:title opf:file-as=\"x\">書</dc:title><![CDATA[<原樣>]]>");
        assert_eq!(found[0].attribute("file-as"), Some("x"));
        assert_eq!(local_name("dc:title"), "title");
        assert_eq!(found[3], Token::Text("<原樣>".to_owned()));
    }
}
