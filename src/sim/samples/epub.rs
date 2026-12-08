//! 合成的 EPUB 3：三章、每章一個小節、目錄（nav）與一張插圖。

use crate::base::numeric::quotient_usize;
use crate::document::zip::build;
use crate::render::graphics::Canvas;

const PARAGRAPHS: [&str; 5] = [
    "清晨的霧從河面慢慢升起，渡口的木板還帶著夜裡的濕氣。老船夫把纜繩繞過木樁，抬頭看了看天色，說今天大概會放晴。",
    "她背著一只舊帆布袋走上船，袋子裡裝著三本筆記和一盒鉛筆。這趟旅程沒有明確的終點，只打算沿著河往下游走，看見喜歡的地方就停下來。",
    "「妳要去哪裡？」船夫問。她想了一下，回答：「去一個可以聽見水聲的地方。」船夫笑了，說這條河兩岸到處都聽得見水聲。",
    "船離岸的時候，霧已經散了一半。遠處的山只露出淡淡的輪廓，像是用很稀的墨畫上去的。她打開筆記本，寫下第一行字：今天，出發。",
    "Along the river, small villages appeared one after another, each with its own bridge and its own way of greeting strangers.",
];
const CHAPTERS: [&str; 3] = ["第一章　渡口", "第二章　下游的村子", "第三章　橋"];
const PARAGRAPHS_PER_CHAPTER: usize = 9;

fn paragraph(index: usize) -> &'static str {
    PARAGRAPHS.get(index % PARAGRAPHS.len()).copied().unwrap_or_default()
}

/// 小節標題：「第一章」之二
fn section(title: &str) -> String {
    format!("{}之二", title.chars().take(3).collect::<String>())
}

fn chapter(number: usize, title: &str) -> String {
    let mut body = vec![format!(r#"<h1 id="c{number}">{title}</h1>"#)];
    for line in 0..PARAGRAPHS_PER_CHAPTER {
        if line == 4 {
            body.push(format!(r#"<h2 id="s{number}">{}</h2>"#, section(title)));
        }
        body.push(format!("<p>{}{}</p>", paragraph(line + number), paragraph(line + 2 * number)));
        if number == 1 && line == 1 {
            body.push(r#"<p class="center"><img src="../images/map.png" alt=""/></p>"#.to_owned());
        }
    }
    let body = body.concat();
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml"><head><title>{title}</title><style>p{{text-indent:2em}}</style></head><body>{body}</body></html>"#
    )
}

fn navigation() -> String {
    let entries = CHAPTERS
        .iter()
        .enumerate()
        .map(|(index, title)| {
            let number = index + 1;
            format!(
                r#"<li><a href="text/ch{number}.xhtml#c{number}">{title}</a><ol><li><a href="text/ch{number}.xhtml#s{number}">{}</a></li></ol></li>"#,
                section(title)
            )
        })
        .collect::<Vec<_>>()
        .concat();
    format!(
        r#"<html xmlns:epub="http://www.idpf.org/2007/ops"><body><nav epub:type="toc"><ol>{entries}</ol></nav></body></html>"#
    )
}

fn package(title: &str, author: &str) -> String {
    let numbers = 1..=CHAPTERS.len();
    let manifest = numbers
        .clone()
        .map(|number| {
            format!(r#"<item id="ch{number}" href="text/ch{number}.xhtml" media-type="application/xhtml+xml"/>"#)
        })
        .collect::<Vec<_>>()
        .concat();
    let spine = numbers.map(|number| format!(r#"<itemref idref="ch{number}"/>"#)).collect::<Vec<_>>().concat();
    format!(
        r#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>{title}</dc:title><dc:creator>{author}</dc:creator></metadata><manifest>{manifest}<item id="nav" href="nav.xhtml" properties="nav" media-type="application/xhtml+xml"/><item id="map" href="images/map.png" media-type="image/png"/></manifest><spine>{spine}</spine></package>"#
    )
}

/// 插圖：灰階的格紋
fn picture() -> Result<Vec<u8>, String> {
    let (width, height) = (240, 140);
    let mut canvas = Canvas::new(width, height, u8::MAX);
    for y in 0..height {
        for x in 0..width {
            let value = quotient_usize(x * 255, width) ^ quotient_usize(y * 255, height);
            canvas.set_pixel(x, y, u8::try_from(value & 0xFF).unwrap_or(u8::MAX));
        }
    }
    let mut bytes = Vec::new();
    canvas.write_png(&mut bytes)?;
    Ok(bytes)
}

/// # Errors
/// 插圖編碼失敗時回傳原因
pub fn book(title: &str, author: &str) -> Result<Vec<u8>, String> {
    let container = r#"<container><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#;
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("mimetype".to_owned(), b"application/epub+zip".to_vec()),
        ("META-INF/container.xml".to_owned(), container.as_bytes().to_vec()),
        ("OEBPS/content.opf".to_owned(), package(title, author).into_bytes()),
        ("OEBPS/nav.xhtml".to_owned(), navigation().into_bytes()),
        ("OEBPS/images/map.png".to_owned(), picture()?),
    ];
    for (index, name) in CHAPTERS.iter().enumerate() {
        files.push((format!("OEBPS/text/ch{}.xhtml", index + 1), chapter(index + 1, name).into_bytes()));
    }
    let borrowed: Vec<(&str, &[u8])> = files.iter().map(|(name, bytes)| (name.as_str(), bytes.as_slice())).collect();
    Ok(build(&borrowed))
}
