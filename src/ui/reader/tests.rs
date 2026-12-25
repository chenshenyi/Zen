//! 閱讀畫面的上下列：用模擬器照腳本點（直式 1440×1920；分頁列在最下面 132 像素、進度條在它上面）。

use std::fs;
use std::path::Path;

use crate::app::{App, Context, Platform};
use crate::data::library::{Jump, Position};
use crate::data::paths::Paths;
use crate::data::settings::{Settings, View};
use crate::document::epub::sample;
use crate::document::pdf;
use crate::render::text::Font;
use crate::sim::Simulator;
use crate::sim::script::run;
use crate::ui::home::Home;

fn reading(root: &Path) -> App<Simulator> {
    let library = Paths::under(root).books;
    fs::create_dir_all(&library).unwrap();
    let chapter = format!("<html><body><p>{}</p></body></html>", "字".repeat(3000));
    let files = ["c1.xhtml", "c2.xhtml", "c3.xhtml", "c4.xhtml"].map(|name| (name, chapter.as_str()));
    fs::write(library.join("長篇.epub"), sample("長篇", &files)).unwrap();
    let font = Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
    let simulator = Simulator::default();
    let context = Context::load(Paths::under(root), font, simulator.unix_time());
    let mut app = App::new(simulator, context, Box::new(Home::default()));
    run(&mut app, "tap 700 200\ntap 720 900\n", root).unwrap();
    app
}

fn fraction(app: &App<Simulator>) -> f32 {
    app.context().library.progress.values().next().map_or(0.0, |progress| progress.fraction)
}

#[test]
fn the_progress_bar_jumps_and_the_tabs_rotate_and_adjust_the_display() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let mut app = reading(root);
    // 進度條的軌道大約從 x 184 到 1374：點正中間
    run(&mut app, "tap 779 1722\n", root).unwrap();
    assert!((fraction(&app) - 0.5).abs() < 0.08, "跳到一半附近：{}", fraction(&app));
    // 分頁列：目錄、書籤、顯示調整、燈光調整、旋轉、跳轉，各 240 寬
    run(&mut app, "tap 1080 1854\n", root).unwrap();
    assert_eq!(app.context().settings.rotation, 1, "旋轉");
    // 橫式 1920×1440：顯示調整在第三格（各 320 寬）；對話框第一列是字級，「＋」在最右邊
    run(&mut app, "tap 800 1374\ntap 1806 706\n", root).unwrap();
    assert!((app.context().settings.font_size - 50.0).abs() < f32::EPSILON, "字級 44 → 50");
    run(&mut app, "tap 960 300\n", root).unwrap();
    let saved = Settings::load(&app.context().paths.config).unwrap();
    assert!((saved.font_size - 50.0).abs() < f32::EPSILON, "關掉對話框時存設定");
}

fn page(app: &App<Simulator>) -> Option<Position> {
    app.context().library.progress.values().next().and_then(|progress| progress.position)
}

fn jumps(app: &App<Simulator>) -> Vec<Jump> {
    app.context().library.progress.values().next().map_or_else(Vec::new, |progress| progress.jumps.clone())
}

/// 讀譜：在第 5 頁放一個跳回第 2 頁的標記，一碰到頁尾的標記就跳過去；在跳轉標記清單改名、刪掉
#[test]
fn a_jump_mark_is_placed_on_one_page_and_jumps_to_another() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let library = Paths::under(root).books;
    fs::create_dir_all(&library).unwrap();
    fs::write(library.join("譜.pdf"), pdf::sample(6)).unwrap();
    let font = Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
    let simulator = Simulator::default();
    let context = Context::load(Paths::under(root), font, simulator.unix_time());
    let mut app = App::new(simulator, context, Box::new(Home::default()));
    // 打開、叫出上下列、用進度條到第 5 頁（75%）
    run(&mut app, "tap 700 200\ntap 720 900\ntap 1076 1722\n", root).unwrap();
    assert_eq!(page(&app), Some(Position::Page { page: 4 }));
    // 分頁列第六格「跳轉」→ 跳轉標記清單，第一項「新增」→ 標記模式；
    // 從進度條滑到 25%（第 2 頁）、翻頁鍵往後再往前（上下列還在）
    run(&mut app, "tap 1296 1854\ntap 700 190\nswipe 1076 1722 481 1722\npress forward\npress backward\n", root)
        .unwrap();
    assert_eq!(page(&app), Some(Position::Page { page: 1 }));
    // 標記模式的分頁列：取消、確認標記；確認後選第一個名稱（頁數）
    run(&mut app, "tap 1080 1854\ntap 700 190\n", root).unwrap();
    let placed = jumps(&app);
    assert_eq!(placed.len(), 1);
    assert_eq!(placed[0].name, "第 2 頁");
    assert_eq!((placed[0].from, placed[0].to), (Position::Page { page: 4 }, Position::Page { page: 1 }));
    assert_eq!(page(&app), Some(Position::Page { page: 4 }), "確認後回到原本那頁");
    // 頁尾左邊的標記：點了跳到第 2 頁；第 2 頁沒有標記
    run(&mut app, "tap 140 1878\n", root).unwrap();
    assert_eq!(page(&app), Some(Position::Page { page: 1 }));
    run(&mut app, "tap 140 1878\n", root).unwrap();
    assert_eq!(page(&app), Some(Position::Page { page: 0 }), "第 2 頁沒有標記：點左下照常往前翻");
    // 回到第 5 頁；長按標記也是一碰到就跳（沒有長按選單）
    run(&mut app, "tap 720 900\ntap 1076 1722\ntap 720 900\nhold 140 1878\n", root).unwrap();
    assert_eq!(page(&app), Some(Position::Page { page: 1 }));
    // 分頁列「書籤」→ 右上角的跳轉標記鍵（最右邊）→ 第一個標記（「新增」下面）→ 改名 → 「反覆」
    run(&mut app, "tap 720 900\ntap 360 1854\ntap 1374 66\ntap 700 310\ntap 700 190\ntap 700 310\n", root).unwrap();
    assert_eq!(jumps(&app)[0].name, "反覆", "改名");
    // 分頁列「跳轉」→ 第一個標記 → 刪除
    run(&mut app, "tap 1296 1854\ntap 700 310\ntap 700 310\n", root).unwrap();
    assert!(jumps(&app).is_empty(), "刪掉");
}

fn bookmarks(app: &App<Simulator>) -> Vec<Position> {
    app.context().library.progress.values().next().map_or_else(Vec::new, |progress| progress.bookmarks.clone())
}

/// 書籤清單：在開頭加書籤、跳到一半，從分頁列的「書籤」打開清單，點第一項回到書籤那裡
#[test]
fn the_bookmark_list_jumps_back_to_a_bookmark() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let mut app = reading(root);
    // 上方列最右邊是書籤鍵（EPUB 沒有筆）
    run(&mut app, "tap 1374 66\n", root).unwrap();
    let marks = bookmarks(&app);
    assert_eq!(marks.len(), 1, "加了書籤");
    run(&mut app, "tap 779 1722\n", root).unwrap();
    assert_ne!(page(&app), Some(marks[0]), "跳到一半");
    // 分頁列第二格「書籤」→ 清單；第一列是那個書籤
    run(&mut app, "tap 360 1854\ntap 700 190\n", root).unwrap();
    assert_eq!(page(&app), Some(marks[0]), "回到書籤的位置");
    // 目錄右上角的書籤鍵（中間）也能打開清單（目錄 → 書籤 → 第一項）；目錄自己的鍵（最左）反白、點了沒反應
    run(&mut app, "tap 720 900\ntap 779 1722\ntap 120 1854\ntap 1110 66\ntap 1242 66\ntap 700 190\n", root).unwrap();
    assert_eq!(page(&app), Some(marks[0]));
}

/// 設定的分頁列：不認得的、重複的略過；「翻轉」轉 180 度
#[test]
fn the_tab_bar_follows_the_settings_and_flip_turns_upside_down() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let config = Paths::under(root).config;
    fs::create_dir_all(&config).unwrap();
    fs::write(config.join("settings.toml"), "tabs = [\"flip\", \"不認得\", \"jumps\", \"flip\"]\n").unwrap();
    let mut app = reading(root);
    // 兩個按鈕，各 720 寬：翻轉、跳轉
    run(&mut app, "tap 360 1854\n", root).unwrap();
    assert_eq!(app.context().settings.rotation, 2, "翻轉");
    run(&mut app, "tap 360 1854\n", root).unwrap();
    assert_eq!(app.context().settings.rotation, 0, "再翻一次轉回來");
}

#[test]
fn progress_is_written_after_a_pause_or_when_leaving_the_book() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let mut app = reading(root);
    let folder = Paths::under(root).data.join("progress");
    let saved = || {
        let file = folder.read_dir().ok()?.next()?.ok()?.path();
        let value = serde_json::from_slice::<serde_json::Value>(&fs::read(file).ok()?).ok()?;
        // 存的是 f32：比較印出來的文字（f32 與讀回來的 f64 印出來一樣）
        value.get("fraction")?.as_f64().map(|number| format!("{number}"))
    };
    let shown = |fraction: f32| Some(format!("{fraction}"));
    run(&mut app, "wait 6\n", root).unwrap();
    let before = saved();
    // 收起上下列再翻兩頁：書庫的進度馬上變，檔案還沒寫
    run(&mut app, "tap 720 900\ntap 1300 1000\ntap 1300 1000\n", root).unwrap();
    let turned = shown(fraction(&app));
    assert_ne!(saved(), turned, "翻頁時不寫檔");
    run(&mut app, "wait 6\n", root).unwrap();
    assert_eq!(saved(), turned, "停手幾秒後寫檔");
    assert_ne!(before, saved());
    run(&mut app, "tap 1300 1000\ntap 720 900\ntap 66 66\n", root).unwrap();
    assert_eq!(saved(), shown(fraction(&app)), "回書庫時寫檔");
}

#[test]
fn writing_with_the_pen_hides_the_bars() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let library = Paths::under(root).books;
    fs::create_dir_all(&library).unwrap();
    fs::write(library.join("講義.pdf"), pdf::sample(3)).unwrap();
    let font = Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
    let simulator = Simulator::default();
    let context = Context::load(Paths::under(root), font, simulator.unix_time());
    let mut app = App::new(simulator, context, Box::new(Home::default()));
    // 打開 PDF、點中間叫出上下列，再用筆寫一筆：進入手寫模式，上下列收起來
    run(&mut app, "tap 700 200\ntap 720 900\ndraw 300 900 600 950\n", root).unwrap();
    assert!(app.context().handwriting, "筆一碰就進入手寫模式");
    run(&mut app, "press forward\n", root).unwrap();
    let before = fraction(&app);
    // 進度條還在的話這一下會跳到一半；收起來了就只是叫出上下列
    run(&mut app, "tap 779 1722\n", root).unwrap();
    assert!((fraction(&app) - before).abs() < f32::EPSILON, "上下列已經收起來：{before} → {}", fraction(&app));
}

/// 文字灰階選黑白：翻頁用快速更新、畫面只有黑白；叫出上下列時照常用灰階
#[test]
fn black_and_white_text_turns_pages_with_fast_updates() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let gray = |app: &App<Simulator>| app.platform().display().pixels().iter().any(|pixel| !matches!(pixel, 0 | 255));
    let mut plain = reading(root);
    run(&mut plain, "press forward\n", root).unwrap();
    assert!(gray(&plain), "預設有反鋸齒的灰階");
    let settings = Settings { mono_text: true, ..Settings::default() };
    settings.save(&Paths::under(root).config).unwrap();
    let mut app = reading(root);
    app.restart_activity();
    run(&mut app, "press forward\n", root).unwrap();
    assert!(!gray(&app));
    assert_eq!(app.activity().fast, 1);
    run(&mut app, "tap 720 900\n", root).unwrap();
    assert!(gray(&app), "上下列");
}

/// 演出清單：從第一頁打開，翻過頭尾接同一場的前後曲，到場次的頭尾停住
#[test]
fn a_setlist_turns_from_one_piece_into_the_next_within_a_concert() {
    let flat = r#"{"version": 1, "sections": [
            {"name": "一", "books": [{"id": "", "file": "甲.pdf"}, {"id": "", "file": "乙.pdf"}]},
            {"name": "二", "books": [{"id": "", "file": "甲.pdf"}]}]}"#;
    let split = r#"{"version": 2, "concerts": [{"name": "一", "sections": [
            {"name": "上", "books": [{"id": "", "file": "甲.pdf"}]},
            {"name": "下", "books": [{"id": "", "file": "乙.pdf"}]}]}]}"#;
    // 先點第一場（列表第一列），再點第一首；分節時上面多一列 80 像素的節標題
    for (list, tap, power_saving) in [(flat, 217, false), (flat, 217, true), (split, 297, false)] {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path();
        let paths = Paths::under(root);
        paths.create();
        fs::write(paths.books.join("甲.pdf"), pdf::sample(2)).unwrap();
        fs::write(paths.books.join("乙.pdf"), pdf::sample(3)).unwrap();
        fs::write(paths.data.join("setlist.json"), list).unwrap();
        let settings = Settings { view: View::Setlist, power_saving, ..Settings::default() };
        settings.save(&paths.config).unwrap();
        let font = Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
        let simulator = Simulator::default();
        let context = Context::load(Paths::under(root), font, simulator.unix_time());
        let mut app = App::new(simulator, context, Box::new(Home::default()));
        let at = |shown: &App<Simulator>, file: &str| {
            let library = &shown.context().library;
            let book = library.books.iter().find(|book| book.path == file).unwrap();
            library.progress.get(&book.id).and_then(|progress| progress.position)
        };
        let page = |page| Some(Position::Page { page });
        run(&mut app, &format!("tap 700 217\ntap 700 {tap}\npress forward\npress forward\n"), root).unwrap();
        assert_eq!(at(&app, "乙.pdf"), page(0), "接到下一首的第一頁");
        run(&mut app, "press forward\npress forward\npress forward\n", root).unwrap();
        assert_eq!(at(&app, "乙.pdf"), page(2), "場次的最後一頁停住");
        run(&mut app, "press backward\npress backward\npress backward\n", root).unwrap();
        assert_eq!(at(&app, "甲.pdf"), page(1), "往回接上一首的最後一頁");
        run(&mut app, "press backward\npress backward\npress forward\n", root).unwrap();
        assert_eq!(at(&app, "甲.pdf"), page(1), "場次的第一頁停住");
    }
}

/// 演出清單先列演出；點進去看那一場，返回鈕回到列表，沒有曲子的場次也進得去
#[test]
fn a_setlist_lists_concerts_before_their_pieces() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let paths = Paths::under(root);
    paths.create();
    fs::write(paths.books.join("甲.pdf"), pdf::sample(2)).unwrap();
    let list = r#"{"version": 1, "sections": [{"name": "空", "books": []},
        {"name": "二", "books": [{"id": "", "file": "甲.pdf"}]}]}"#;
    fs::write(paths.data.join("setlist.json"), list).unwrap();
    Settings { view: View::Setlist, ..Settings::default() }.save(&paths.config).unwrap();
    let font = Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
    let simulator = Simulator::default();
    let context = Context::load(Paths::under(root), font, simulator.unix_time());
    let mut app = App::new(simulator, context, Box::new(Home::default()));
    let opened = |shown: &App<Simulator>| shown.context().library.progress.len();
    // 進空的場次點第一列：沒有東西可開；返回後進第二場打開曲子
    run(&mut app, "tap 700 217\ntap 700 217\n", root).unwrap();
    assert_eq!(opened(&app), 0);
    run(&mut app, "tap 66 66\ntap 700 387\ntap 700 217\npress forward\n", root).unwrap();
    assert_eq!(opened(&app), 1, "第二場的曲子打開了");
}
