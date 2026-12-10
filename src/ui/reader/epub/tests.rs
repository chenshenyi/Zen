use std::path::Path;

use super::*;
use crate::data::paths::Paths;
use crate::document::epub::sample;
use crate::document::zip::Archive;
use crate::render::text::Font;

#[test]
fn neighbouring_chapters_are_laid_out_ahead_and_far_ones_dropped() {
    let folder = tempfile::tempdir().unwrap();
    let font = Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
    let context = Context::load(Paths::under(folder.path()), font, 0);
    let chapters = [("一.xhtml", "<p>甲</p>"), ("二.xhtml", "<p>乙</p>"), ("三.xhtml", "<p>丙</p>")];
    let epub = Epub::from_archive(Archive::from_bytes(sample("書", &chapters)).unwrap()).unwrap();
    let mut document = EpubDocument::new(epub);
    let frame = Rect::new(80, 80, 1360, 1800);
    document.go_to(Position::Text { chapter: 0, offset: 0 }, frame, &context);
    assert!(!document.layouts.contains_key(&1));
    document.prepare(frame, &context, &[]);
    assert!(document.layouts.contains_key(&1), "一頁的章：下一章先排好");
    document.go_to(Position::Text { chapter: 2, offset: 0 }, frame, &context);
    document.prepare(frame, &context, &[]);
    let mut kept: Vec<usize> = document.layouts.keys().copied().collect();
    kept.sort_unstable();
    assert_eq!(kept, [1, 2], "第一章離太遠，丟掉");
}

#[test]
fn power_saving_lays_out_nothing_ahead_but_still_drops_far_chapters() {
    let folder = tempfile::tempdir().unwrap();
    let font = Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
    let mut context = Context::load(Paths::under(folder.path()), font, 0);
    context.settings.power_saving = true;
    let chapters = [("一.xhtml", "<p>甲</p>"), ("二.xhtml", "<p>乙</p>"), ("三.xhtml", "<p>丙</p>")];
    let epub = Epub::from_archive(Archive::from_bytes(sample("書", &chapters)).unwrap()).unwrap();
    let mut document = EpubDocument::new(epub);
    let frame = Rect::new(80, 80, 1360, 1800);
    document.go_to(Position::Text { chapter: 0, offset: 0 }, frame, &context);
    document.prepare(frame, &context, &[]);
    assert!(!document.layouts.contains_key(&1), "省電模式不先排下一章");
    document.go_to(Position::Text { chapter: 2, offset: 0 }, frame, &context);
    document.prepare(frame, &context, &[]);
    let kept: Vec<usize> = document.layouts.keys().copied().collect();
    assert_eq!(kept, [2], "離太遠的照樣丟掉");
}

/// Zen 文字 EPUB：第一章切成兩個小檔，第二章一個（`docs/epub.md`）
fn text_epub() -> Epub {
    use crate::document::zip::build;
    let page = |body: &str| format!("<html><body>{body}</body></html>");
    let opf = r##"<package><metadata><dc:title>書</dc:title>
        <meta property="zen:profile">text 1</meta><meta property="zen:chars">13</meta>
        <meta refines="#a1" property="zen:chars">5</meta><meta refines="#a2" property="zen:chars">2</meta>
        <meta refines="#b1" property="zen:chars">6</meta></metadata>
        <manifest><item id="nav" href="nav.xhtml" properties="nav" media-type="application/xhtml+xml"/>
        <item id="a1" href="a1.xhtml" media-type="application/xhtml+xml"/>
        <item id="a2" href="a2.xhtml" media-type="application/xhtml+xml"/>
        <item id="b1" href="b1.xhtml" media-type="application/xhtml+xml"/></manifest>
        <spine><itemref idref="a1"/><itemref idref="a2"/><itemref idref="b1"/></spine></package>"##;
    let nav =
        r#"<nav epub:type="toc"><ol><li><a href="a1.xhtml">一</a></li><li><a href="b1.xhtml">二</a></li></ol></nav>"#;
    let files: Vec<(String, Vec<u8>)> = vec![
        ("mimetype".to_owned(), b"application/epub+zip".to_vec()),
        (
            "META-INF/container.xml".to_owned(),
            br#"<container><rootfiles><rootfile full-path="content.opf"/></rootfiles></container>"#.to_vec(),
        ),
        ("content.opf".to_owned(), opf.as_bytes().to_vec()),
        ("nav.xhtml".to_owned(), page(nav).into_bytes()),
        ("a1.xhtml".to_owned(), page("<h1>一</h1><p>甲乙</p>").into_bytes()),
        ("a2.xhtml".to_owned(), page("<p>丙</p>").into_bytes()),
        ("b1.xhtml".to_owned(), page("<h1>二</h1><p>丁戊己</p>").into_bytes()),
    ];
    let borrowed: Vec<(&str, &[u8])> = files.iter().map(|(name, bytes)| (name.as_str(), bytes.as_slice())).collect();
    Epub::from_archive(Archive::from_bytes(build(&borrowed)).unwrap()).unwrap()
}

#[test]
fn small_files_of_one_chapter_are_laid_out_together() {
    let folder = tempfile::tempdir().unwrap();
    let font = Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
    let context = Context::load(Paths::under(folder.path()), font, 0);
    let epub = text_epub();
    assert!(epub.text);
    assert_eq!(epub.sections(), [0, 2], "第二個小檔接著第一個");
    let mut document = EpubDocument::new(epub);
    let frame = Rect::new(80, 80, 1360, 1800);
    // 第二個小檔的開頭（「丙」）：在第一段、段內第 5 個字（「一」1+1、「甲乙」2+1）
    document.go_to(Position::Text { chapter: 1, offset: 0 }, frame, &context);
    assert_eq!((document.section, document.offset, document.page_count), (0, 5, 1), "同一章排在同一頁");
    assert_eq!(document.position(), Position::Text { chapter: 1, offset: 0 }, "記回去還是檔與檔內位置");
    assert!(document.shows(Position::Text { chapter: 0, offset: 0 }, frame, &context));
    assert!((document.fraction() - 5.0 / 13.0).abs() < 0.01, "照字數算：{}", document.fraction());
    assert_eq!(document.current_entry(), Some(0));
    assert!(document.turn(true, frame, &context));
    assert_eq!(document.position(), Position::Text { chapter: 2, offset: 0 }, "下一頁是第二章");
    assert_eq!(document.current_entry(), Some(1));
    document.go_to_entry(0, frame, &context);
    assert_eq!(document.position(), Position::Text { chapter: 0, offset: 0 });
}
