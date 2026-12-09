use std::path::Path;
use std::sync::LazyLock;

use super::*;
use crate::document::epub::content::parse;

static FONT: LazyLock<Font> = LazyLock::new(|| Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap());
const TYPOGRAPHY: Typography = Typography { size: 40.0, line_height: 1.5, paragraph_spacing: 0.0, vertical: false };

fn pages_of(source: &str, frame: Rect) -> Vec<Page> {
    paginate(&parse(source, "a.xhtml").blocks, &FONT, frame, TYPOGRAPHY, &|_| Some((100, 50)))
}

fn line_tops(source: &str, typography: Typography) -> Vec<i32> {
    let pages = paginate(&parse(source, "a.xhtml").blocks, &FONT, Rect::new(0, 0, 400, 2000), typography, &|_| None);
    pages[0]
        .items
        .iter()
        .filter_map(|item| if let Item::Text { origin, .. } = item { Some(origin.y) } else { None })
        .collect()
}

#[test]
fn paragraph_spacing_only_follows_line_breaks() {
    // 第一段會自動換成兩行；第二段用 <br> 分成兩行
    let source = format!("<p>{}</p><p>甲<br/>乙</p>", "天地玄黃宇宙洪荒天地玄黃宇宙洪荒");
    let spaced = Typography { paragraph_spacing: 0.5, ..TYPOGRAPHY };
    let tight = line_tops(&source, TYPOGRAPHY);
    let loose = line_tops(&source, spaced);
    let steps = |tops: &[i32]| tops.windows(2).map(|pair| pair[1] - pair[0]).collect::<Vec<_>>();
    assert_eq!(steps(&tight), [60, 60, 60], "沒有段距時都是行高");
    assert_eq!(steps(&loose), [60, 80, 80], "自動換行只有行高；段落之間、<br> 之後多 20（0.5 × 40）");
    assert_eq!(tight[0], loose[0], "頁首不加段距");
}

#[test]
fn long_chapters_split_into_pages_that_find_their_offsets() {
    let paragraph = format!("<p>{}</p>", "天地玄黃宇宙洪荒".repeat(20));
    let pages = pages_of(&paragraph.repeat(6), Rect::new(0, 0, 400, 600));
    assert!(pages.len() > 5, "{} 頁", pages.len());
    assert!(pages.windows(2).all(|pair| pair[0].start < pair[1].start), "每頁的起點遞增");
    let third = pages[3].start;
    assert_eq!(page_of(&pages, third), 3);
    assert_eq!(page_of(&pages, third + 1), 3);
    assert_eq!(page_of(&pages, 0), 0);
    let lines_per_page = pages[1].items.len();
    assert_eq!(lines_per_page, 10, "600 高、行高 60");
}

#[test]
fn chinese_paragraphs_indent_two_characters_and_headings_center() {
    let pages = pages_of(
        "<h2 style=\"text-align:center\">章名</h2><p>內文開始</p><p>Latin text</p>",
        Rect::new(0, 0, 800, 1000),
    );
    let origins: Vec<Point> = pages[0]
        .items
        .iter()
        .filter_map(|item| if let Item::Text { origin, .. } = item { Some(*origin) } else { None })
        .collect();
    assert!(origins[0].x > 250, "置中的標題：{:?}", origins[0]);
    assert_eq!(origins[1].x, 80, "中文段落縮兩字");
    assert_eq!(origins[2].x, 0, "西文段落不縮");
}

#[test]
fn images_scale_to_the_page_and_empty_chapters_still_have_a_page() {
    let pages = pages_of("<p>字</p><img src=\"x.png\"/>", Rect::new(0, 0, 600, 800));
    let image =
        pages[0].items.iter().find_map(|item| if let Item::Image { rect, .. } = item { Some(*rect) } else { None });
    assert_eq!(image.map(Rect::width), Some(300), "100 寬放大到最多 3 倍");
    assert_eq!(pages_of("", Rect::new(0, 0, 600, 800)).len(), 1);
}

#[test]
fn vertical_text_runs_in_columns_from_right_to_left() {
    let vertical = Typography { vertical: true, ..TYPOGRAPHY };
    let source = format!("<p>{}</p><img src=\"x.png\"/>", "天地玄黃宇宙洪荒".repeat(2));
    let pages =
        paginate(&parse(&source, "a.xhtml").blocks, &FONT, Rect::new(0, 0, 600, 400), vertical, &|_| Some((100, 50)));
    let columns: Vec<Point> = pages[0]
        .items
        .iter()
        .filter_map(|item| if let Item::Column { origin, .. } = item { Some(*origin) } else { None })
        .collect();
    assert!(columns.len() >= 2, "{columns:?}");
    assert_eq!(columns[0], Point::new(570, 80), "第一欄在最右邊、中線離右緣半個行高，縮兩字");
    assert_eq!(columns[1], Point::new(510, 0), "下一欄往左一個行高");
    let image =
        pages[0].items.iter().find_map(|item| if let Item::Image { rect, .. } = item { Some(*rect) } else { None });
    let image = image.expect("圖片");
    assert_eq!((image.width(), image.height()), (300, 150), "圖片直立、放大 3 倍");
    assert!(image.right <= columns[columns.len() - 1].x - 30, "圖片排在字的左邊：{image:?}");
    assert_eq!(image.top, 125, "上下置中");
}
