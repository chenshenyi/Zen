//! 操作腳本：一行一個動作，`#` 之後是註解。座標是目前方向下的畫面像素。
//!
//! - `tap x y`、`hold x y`：點一下、長按
//! - `swipe x1 y1 x2 y2`：滑動
//! - `press forward|backward|power`：按鍵
//! - `draw x1 y1 x2 y2 …`：手寫筆畫一筆；`erase …` 按著橡皮擦鍵畫過去
//! - `wait 秒`：時間往前走（時鐘會變）
//! - `idle 秒`：照裝置的執行迴圈過這段時間、沒有輸入（等到 `App::next_wake` 就醒來 `tick`），
//!   印出這段時間的活動（醒來幾次、送了幾次螢幕更新）；中途休眠就睡到結束
//! - `shot 名稱`：把螢幕存成 `<輸出資料夾>/名稱.png`；`shot-asleep 名稱` 存最後一次休眠時的螢幕

use std::fs::File;
use std::io::BufWriter;
use std::mem;
use std::path::Path;

use super::Simulator;
use crate::app::{App, Refresh};
use crate::base::geometry::{Point, Rect};
use crate::base::numeric::quotient;
use crate::input::{Button, Input, Phase};

/// 一次點擊或按鍵的長度（秒）
const TAP: f64 = 0.05;
const HOLD: f64 = 0.8;
/// 動作之間的間隔
const GAP: f64 = 0.3;
/// 滑動與手寫中間插幾個點
const STEPS: i32 = 8;

fn numbers(words: &[&str]) -> Result<Vec<i32>, String> {
    words.iter().map(|word| word.parse::<i32>().map_err(|error| format!("「{word}」不是整數：{error}"))).collect()
}

fn point(values: &[i32], at: usize) -> Result<Point, String> {
    match (values.get(at), values.get(at + 1)) {
        (Some(x), Some(y)) => Ok(Point::new(*x, *y)),
        _ => Err("座標要成對".to_owned()),
    }
}

const fn lerp(from: Point, to: Point, step: i32) -> Point {
    Point::new(from.x + quotient((to.x - from.x) * step, STEPS), from.y + quotient((to.y - from.y) * step, STEPS))
}

/// 執行腳本，回傳每張截圖的說明（螢幕更新了幾次、範圍）
///
/// # Errors
/// 腳本格式錯誤或存不了截圖時回傳原因（含行號）
pub fn run(app: &mut App<Simulator>, script: &str, output: &Path) -> Result<Vec<String>, String> {
    let mut report = Vec::new();
    for (number, line) in script.lines().enumerate() {
        let line = line.split('#').next().unwrap_or_default().trim();
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some((&command, arguments)) = words.split_first() else { continue };
        step(app, command, arguments, output, &mut report)
            .map_err(|error| format!("第 {} 行「{line}」：{error}", number + 1))?;
    }
    Ok(report)
}

fn touch(app: &mut App<Simulator>, phase: Phase, point: Point) {
    let time = app.platform().elapsed;
    app.input(Input::Touch { id: 0, phase, point, time });
}

fn advance(app: &mut App<Simulator>, seconds: f64) {
    app.platform_mut().elapsed += seconds;
}

fn step(
    app: &mut App<Simulator>,
    command: &str,
    arguments: &[&str],
    output: &Path,
    report: &mut Vec<String>,
) -> Result<(), String> {
    match command {
        "tap" | "hold" => {
            let at = point(&numbers(arguments)?, 0)?;
            touch(app, Phase::Down, at);
            advance(app, if command == "tap" { TAP } else { HOLD });
            touch(app, Phase::Up, at);
        }
        "swipe" => swipe(app, &numbers(arguments)?)?,
        "draw" => draw(app, &numbers(arguments)?)?,
        "erase" => {
            let pressed_at = app.platform().elapsed;
            app.input(Input::Button { button: Button::Eraser, pressed: true, time: pressed_at });
            draw(app, &numbers(arguments)?)?;
            let released_at = app.platform().elapsed;
            app.input(Input::Button { button: Button::Eraser, pressed: false, time: released_at });
        }
        "press" => {
            let button = match arguments.first().copied() {
                Some("forward") => Button::Forward,
                Some("backward") => Button::Backward,
                Some("power") => Button::Power,
                other => return Err(format!("不認得的按鍵 {other:?}")),
            };
            let held = match arguments.get(1) {
                Some(word) => word.parse().map_err(|_ignored| format!("按住的秒數不是數字：{word}"))?,
                None => TAP,
            };
            let time = app.platform().elapsed;
            app.input(Input::Button { button, pressed: true, time });
            advance(app, held);
            app.input(Input::Button { button, pressed: false, time: time + held });
        }
        "wait" => {
            let seconds: f64 = arguments.first().and_then(|word| word.parse().ok()).ok_or("wait 要秒數")?;
            advance(app, seconds);
            app.tick();
            return Ok(());
        }
        "idle" => {
            let seconds: f64 = arguments.first().and_then(|word| word.parse().ok()).ok_or("idle 要秒數")?;
            report.push(idle(app, seconds));
            return Ok(());
        }
        "shot" => {
            let name = arguments.first().ok_or("shot 要名稱")?;
            report.push(shot(app, name, output)?);
            return Ok(());
        }
        "shot-asleep" => {
            let name = arguments.first().ok_or("shot-asleep 要名稱")?;
            let canvas = app.platform().asleep.as_ref().ok_or("還沒休眠過")?;
            let path = output.join(format!("{name}.png"));
            let file = File::create(&path).map_err(|error| format!("寫不了 {}：{error}", path.display()))?;
            canvas.write_png(BufWriter::new(file))?;
            return Ok(());
        }
        other => return Err(format!("不認得的動作 {other}")),
    }
    advance(app, GAP);
    Ok(())
}

/// 照裝置的執行迴圈（`src/bin/zen.rs`）過 `seconds` 秒、沒有輸入，回傳這段時間的活動；休眠了就睡到結束
fn idle(app: &mut App<Simulator>, seconds: f64) -> String {
    let end = app.platform().elapsed + seconds;
    let slept = app.platform().suspended;
    app.restart_activity();
    while app.platform().suspended == slept {
        let wake = app.next_wake();
        if app.platform().elapsed + wake > end {
            break;
        }
        advance(app, wake);
        app.tick();
    }
    let line = if app.platform().suspended == slept {
        app.activity().report(end, &format!("idle {seconds}"))
    } else {
        let asleep = app.platform().elapsed;
        format!(
            "{}；之後睡到結束",
            app.logged_activity().report(asleep, &format!("idle {seconds}，{asleep:.0} 秒休眠"))
        )
    };
    app.platform_mut().elapsed = end;
    line
}

fn shot(app: &mut App<Simulator>, name: &str, output: &Path) -> Result<String, String> {
    let path = output.join(format!("{name}.png"));
    let file = File::create(&path).map_err(|error| format!("寫不了 {}：{error}", path.display()))?;
    app.platform().display().write_png(BufWriter::new(file))?;
    let presents = mem::take(&mut app.platform_mut().presents);
    let area = presents.iter().fold(Rect::default(), |union, (rect, _)| union.union(*rect));
    let full = presents.iter().filter(|(_, refresh)| *refresh == Refresh::Full).count();
    Ok(format!("{name}: 更新 {} 次（全畫面閃 {full} 次），範圍 {}×{}", presents.len(), area.width(), area.height()))
}

fn swipe(app: &mut App<Simulator>, values: &[i32]) -> Result<(), String> {
    let (from, to) = (point(values, 0)?, point(values, 2)?);
    touch(app, Phase::Down, from);
    for index in 1..STEPS {
        advance(app, 0.02);
        touch(app, Phase::Move, lerp(from, to, index));
    }
    advance(app, 0.02);
    touch(app, Phase::Up, to);
    Ok(())
}

fn draw(app: &mut App<Simulator>, values: &[i32]) -> Result<(), String> {
    let mut previous = point(values, 0)?;
    app.input(Input::Pen { phase: Phase::Down, point: previous, pressure: 0.5, time: app.platform().elapsed });
    for at in (2..values.len()).step_by(2) {
        let next = point(values, at)?;
        for index in 1..=STEPS {
            advance(app, 0.005);
            let time = app.platform().elapsed;
            app.input(Input::Pen { phase: Phase::Move, point: lerp(previous, next, index), pressure: 0.5, time });
        }
        previous = next;
    }
    app.input(Input::Pen { phase: Phase::Up, point: previous, pressure: 0.0, time: app.platform().elapsed });
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::app::{Context, Outcome, Platform};
    use crate::data::paths::Paths;
    use crate::data::settings::{Settings, SortBy};
    use crate::document::pdf;
    use crate::render::text::Font;
    use crate::ui::home::Home;

    fn app(root: &Path) -> App<Simulator> {
        let font = Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
        let simulator = Simulator::default();
        let context = Context::load(Paths::under(root), font, simulator.unix_time());
        App::new(simulator, context, Box::new(Home::default()))
    }

    #[test]
    fn menus_change_settings_and_only_changed_pixels_are_sent() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Paths::under(temporary.path()).books;
        fs::create_dir_all(&library).unwrap();
        for title in ["乙書", "甲書"] {
            fs::write(library.join(format!("{title}.epub")), title).unwrap();
        }
        let mut app = app(temporary.path());
        let script = "shot first\ntap 1236 66\ntap 1000 372\nshot sorted\nwait 60\nshot clock\n";
        let report = run(&mut app, script, temporary.path()).unwrap();
        assert!(report[0].contains("全畫面閃 1 次"), "{report:?}");
        assert_eq!(app.context().settings.sort.by, SortBy::Added, "選單第三項（方向之後）是加入時間");
        let saved = Settings::load(&Paths::under(temporary.path()).config).unwrap();
        assert_eq!(saved.sort.by, SortBy::Added, "設定有存檔");
        assert!(report[2].starts_with("clock: 更新 1 次"), "{report:?}");
        assert!(!report[2].contains("1440×"), "時鐘變了只送那一小塊：{report:?}");
        assert!(temporary.path().join("sorted.png").exists());
    }

    #[test]
    fn the_main_menu_toggles_power_saving_and_saves_it() {
        let temporary = tempfile::tempdir().unwrap();
        let mut app = app(temporary.path());
        run(&mut app, "tap 1368 66\ntap 1100 548\n", temporary.path()).unwrap();
        assert!(app.context().settings.power_saving, "主選單第四項是省電模式");
        assert!(Settings::load(&Paths::under(temporary.path()).config).unwrap().power_saving, "設定有存檔");
        run(&mut app, "tap 1368 66\ntap 1100 548\n", temporary.path()).unwrap();
        assert!(!app.context().settings.power_saving, "再點一次關掉");
    }

    #[test]
    fn pen_strokes_on_a_pdf_are_saved_and_the_eraser_removes_them() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Paths::under(temporary.path()).books;
        fs::create_dir_all(&library).unwrap();
        fs::write(library.join("講義.pdf"), pdf::sample(2)).unwrap();
        let mut app = app(temporary.path());
        let report =
            run(&mut app, "tap 700 200\nshot open\ndraw 400 600 900 700\nshot drawn\n", temporary.path()).unwrap();
        assert!(report[1].contains("全畫面閃 0 次"), "{report:?}");
        assert!(report[1].contains("更新") && !report[1].contains("1440×"), "筆畫只更新那一塊：{report:?}");
        let folder = Paths::under(temporary.path()).data.join("ink");
        let ink = || fs::read_to_string(folder.read_dir().unwrap().next().unwrap().unwrap().path()).unwrap();
        let written = || folder.read_dir().is_ok_and(|mut entries| entries.next().is_some());
        assert!(!written(), "抬筆時不寫檔");
        run(&mut app, "wait 6\n", temporary.path()).unwrap();
        assert!(ink().contains("points"), "停手幾秒後寫檔：{}", ink());
        run(&mut app, "erase 650 650 650 650\nwait 6\n", temporary.path()).unwrap();
        assert!(!ink().contains("points"), "擦掉了：{}", ink());
    }

    #[test]
    fn power_sleeps_on_a_short_press_and_exits_when_held() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Paths::under(temporary.path()).books;
        fs::create_dir_all(&library).unwrap();
        let mut app = app(temporary.path());
        run(&mut app, "press power\n", temporary.path()).unwrap();
        assert_eq!((app.platform().suspended, app.outcome()), (1, None));
        run(&mut app, "press power 3.5\n", temporary.path()).unwrap();
        assert_eq!((app.platform().suspended, app.outcome()), (1, Some(Outcome::Exit)));
    }

    #[test]
    fn taps_closer_than_the_interval_or_while_busy_are_dropped() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Paths::under(temporary.path()).books;
        fs::create_dir_all(&library).unwrap();
        let mut app = app(temporary.path());
        let tap = |target: &mut App<Simulator>, time: f64| {
            target.input(Input::Touch { id: 0, phase: Phase::Down, point: Point::new(1236, 66), time });
            target.input(Input::Touch { id: 0, phase: Phase::Up, point: Point::new(1236, 66), time: time + 0.05 });
        };
        let presented = |target: &App<Simulator>| target.platform().presents.len();
        let before = presented(&app);
        // 第一下 10 秒點的，處理到 12 秒才完
        app.platform_mut().elapsed = 12.0;
        tap(&mut app, 10.0);
        let opened = presented(&app);
        assert!(opened > before, "第一下打開選單");
        tap(&mut app, 10.1);
        assert_eq!(presented(&app), opened, "0.1 秒後的第二下丟掉");
        tap(&mut app, 11.0);
        assert_eq!(presented(&app), opened, "處理完之前就發生的點擊丟掉");
        tap(&mut app, 12.5);
        assert!(presented(&app) > opened, "之後的點擊照常處理");
    }

    #[test]
    fn a_batch_of_pen_moves_is_sent_to_the_screen_once() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Paths::under(temporary.path()).books;
        fs::create_dir_all(&library).unwrap();
        fs::write(library.join("講義.pdf"), pdf::sample(2)).unwrap();
        let mut app = app(temporary.path());
        // 先寫一筆：筆碰到 PDF 就進入手寫模式（切換時重畫頁尾的提示）
        run(&mut app, "tap 700 200\ndraw 100 1500 200 1500\n", temporary.path()).unwrap();
        assert!(app.context().handwriting && app.platform().handwriting, "筆一碰到就進入手寫模式");
        let before = app.platform().presents.len();
        let pen = |phase, x, time| Input::Pen { phase, point: Point::new(x, 700), pressure: 0.5, time };
        let mut batch = vec![pen(Phase::Down, 400, 20.0)];
        batch.extend((1..30).map(|step| pen(Phase::Move, 400 + step * 10, f64::from(step).mul_add(0.005, 20.0))));
        app.inputs(batch);
        let sent = &app.platform().presents[before..];
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(sent[0].0.width() >= 290, "整條線一起送：{sent:?}");
        assert_eq!(sent[0].1, Refresh::Fast);
    }

    /// 打開一份 PDF、叫出上方列、按最右邊的筆：進入手寫模式
    fn handwriting(root: &Path) -> App<Simulator> {
        let library = Paths::under(root).books;
        fs::create_dir_all(&library).unwrap();
        fs::write(library.join("講義.pdf"), pdf::sample(3)).unwrap();
        let mut app = app(root);
        run(&mut app, "tap 700 200\ntap 720 900\ntap 1374 66\n", root).unwrap();
        app
    }

    #[test]
    fn handwriting_mode_ignores_touch_until_a_page_key_is_pressed() {
        let temporary = tempfile::tempdir().unwrap();
        let mut app = handwriting(temporary.path());
        assert!(app.context().handwriting && app.platform().handwriting, "按筆進入手寫模式，螢幕驅動跟著切換");
        let before = app.platform().presents.len();
        // 點右邊（平常會翻頁）、點中間（平常叫出上方列）：都不理
        run(&mut app, "tap 1300 900\ntap 720 900\n", temporary.path()).unwrap();
        assert_eq!(app.platform().presents.len(), before, "觸控完全不理");
        run(&mut app, "draw 400 600 900 700\n", temporary.path()).unwrap();
        let sent = &app.platform().presents[before..];
        assert!(sent.iter().any(|(_, refresh)| *refresh == Refresh::Fast), "寫的時候用快速模式：{sent:?}");
        assert_eq!(sent.last().map(|(_, refresh)| *refresh), Some(Refresh::Partial), "抬筆後用灰階補一次：{sent:?}");
        let page = app.context().library.progress.values().next().and_then(|progress| progress.position);
        run(&mut app, "press forward\n", temporary.path()).unwrap();
        assert!(!app.context().handwriting && !app.platform().handwriting, "按翻頁鍵結束手寫模式");
        let after = app.context().library.progress.values().next().and_then(|progress| progress.position);
        assert_eq!(after, page, "結束手寫模式的那一下不翻頁");
        let shown = app.platform().presents.len();
        run(&mut app, "tap 720 900\n", temporary.path()).unwrap();
        assert!(app.platform().presents.len() > shown, "觸控恢復");
    }

    #[test]
    fn sleeping_ends_handwriting_mode() {
        let temporary = tempfile::tempdir().unwrap();
        let mut app = handwriting(temporary.path());
        run(&mut app, "press power\n", temporary.path()).unwrap();
        assert!(!app.context().handwriting && !app.platform().handwriting);
    }

    #[test]
    fn touches_right_after_the_pen_are_treated_as_a_palm() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Paths::under(temporary.path()).books;
        fs::create_dir_all(&library).unwrap();
        fs::write(library.join("講義.pdf"), pdf::sample(3)).unwrap();
        let mut app = app(temporary.path());
        run(&mut app, "tap 700 200\n", temporary.path()).unwrap();
        // 寫完馬上按翻頁鍵結束手寫模式，再馬上點右邊
        let start = app.platform().elapsed;
        let at = |offset: f64| start + offset;
        let pen = |phase, time| Input::Pen { phase, point: Point::new(400, 600), pressure: 0.5, time };
        app.inputs([pen(Phase::Down, at(0.0)), pen(Phase::Up, at(0.1))]);
        let key = |pressed, time| Input::Button { button: Button::Forward, pressed, time };
        app.inputs([key(true, at(0.15)), key(false, at(0.2))]);
        assert!(!app.context().handwriting);
        let tap = |target: &mut App<Simulator>, time: f64| {
            target.platform_mut().elapsed = time;
            target.input(Input::Touch { id: 0, phase: Phase::Down, point: Point::new(1300, 900), time });
            target.input(Input::Touch { id: 0, phase: Phase::Up, point: Point::new(1300, 900), time: time + 0.05 });
        };
        let before = app.platform().presents.len();
        tap(&mut app, at(0.3));
        assert_eq!(app.platform().presents.len(), before, "筆剛離開時的點擊當成手掌");
        tap(&mut app, at(1.5));
        assert!(app.platform().presents.len() > before, "過一會兒就照常翻頁");
    }

    #[test]
    fn a_redraw_in_the_middle_of_a_stroke_keeps_it_on_screen() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Paths::under(temporary.path()).books;
        fs::create_dir_all(&library).unwrap();
        fs::write(library.join("講義.pdf"), pdf::sample(2)).unwrap();
        let mut app = app(temporary.path());
        run(&mut app, "tap 700 200\n", temporary.path()).unwrap();
        let pen = |phase, x, time| Input::Pen { phase, point: Point::new(x, 700), pressure: 0.5, time };
        app.input(pen(Phase::Down, 400, 20.0));
        app.input(pen(Phase::Move, 800, 20.1));
        app.redraw(Refresh::Partial);
        assert!(app.platform().display().pixel(600, 700) < 128, "重畫後還看得到寫到一半的線");
    }

    #[test]
    fn idle_follows_the_run_loop_and_reports_what_it_did() {
        let temporary = tempfile::tempdir().unwrap();
        let mut app = app(temporary.path());
        let report = run(&mut app, "idle 300\n", temporary.path()).unwrap();
        let line = report.first().unwrap();
        assert!(line.contains("定時醒來 4 次"), "每分鐘醒來換時鐘（9:42～9:45）：{line}");
        assert!(line.contains("送螢幕 4 次"), "每次換分鐘都送一次狀態列：{line}");
        let asleep = run(&mut app, "idle 1200\n", temporary.path()).unwrap();
        let asleep = asleep.first().unwrap();
        assert!(asleep.contains("之後睡到結束"), "十分鐘沒操作就休眠：{asleep}");
        assert!(asleep.contains("600 秒休眠"), "{asleep}");
        assert_eq!(app.platform().suspended, 1);
    }

    #[test]
    fn reading_a_page_does_not_wake_for_the_clock() {
        let temporary = tempfile::tempdir().unwrap();
        let library = Paths::under(temporary.path()).books;
        fs::create_dir_all(&library).unwrap();
        fs::write(library.join("講義.pdf"), pdf::sample(2)).unwrap();
        let mut app = app(temporary.path());
        let report = run(&mut app, "tap 700 200\nidle 300\ntap 700 1000\nidle 300\n", temporary.path()).unwrap();
        let reading = report.first().unwrap();
        assert!(reading.contains("定時醒來 0 次"), "停在一頁不用醒來：{reading}");
        assert!(reading.contains("重畫 0 次"), "{reading}");
        let chrome = &report[1];
        assert!(chrome.contains("定時醒來 5 次"), "叫出上方列（有時鐘）就每分鐘換：{chrome}");
    }

    #[test]
    fn script_errors_name_the_line() {
        let temporary = tempfile::tempdir().unwrap();
        let mut app = app(temporary.path());
        let error = run(&mut app, "# 註解\n\ntap 1 x\n", temporary.path()).unwrap_err();
        assert!(error.starts_with("第 3 行"), "{error}");
    }
}
