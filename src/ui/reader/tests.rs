//! 閱讀畫面的上下列：用模擬器照腳本點（直式 1440×1920；分頁列在最下面 132 像素、進度條在它上面）。

use std::fs;
use std::path::Path;

use crate::app::{App, Context, Platform};
use crate::data::paths::Paths;
use crate::data::settings::Settings;
use crate::document::epub::sample;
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
    // 分頁列：目錄、顯示調整、燈光調整、旋轉，各 360 寬
    run(&mut app, "tap 1260 1854\n", root).unwrap();
    assert_eq!(app.context().settings.rotation, 1, "旋轉");
    // 橫式 1920×1440：顯示調整在第二格；對話框第一列是字級，「＋」在最右邊
    run(&mut app, "tap 720 1374\ntap 1806 970\n", root).unwrap();
    assert!((app.context().settings.font_size - 50.0).abs() < f32::EPSILON, "字級 44 → 50");
    run(&mut app, "tap 960 300\n", root).unwrap();
    let saved = Settings::load(&app.context().paths.config).unwrap();
    assert!((saved.font_size - 50.0).abs() < f32::EPSILON, "關掉對話框時存設定");
}
