//! 操作腳本：一行一個動作，`#` 之後是註解。座標是目前方向下的畫面像素。
//!
//! - `tap x y`、`hold x y`：點一下、長按
//! - `swipe x1 y1 x2 y2`：滑動
//! - `press forward|backward|power`：按鍵
//! - `draw x1 y1 x2 y2 …`：手寫筆畫一筆；`erase …` 按著橡皮擦鍵畫過去
//! - `wait 秒`：時間往前走（時鐘會變）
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
    use std::path::PathBuf;

    use super::*;
    use crate::app::{Context, Outcome, Platform};
    use crate::data::settings::{Settings, SortKey};
    use crate::document::pdf;
    use crate::render::text::Font;
    use crate::ui::home::Home;

    fn app(library: PathBuf, data: PathBuf) -> App<Simulator> {
        Settings { library, ..Settings::default() }.save(&data).unwrap();
        let font = Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
        let simulator = Simulator::default();
        let context = Context::load(data, font, simulator.unix_time());
        App::new(simulator, context, Box::new(Home::default()))
    }

    #[test]
    fn menus_change_settings_and_only_changed_pixels_are_sent() {
        let temporary = tempfile::tempdir().unwrap();
        let library = temporary.path().join("書庫");
        fs::create_dir_all(&library).unwrap();
        for title in ["乙書", "甲書"] {
            fs::write(library.join(format!("{title}.epub")), title).unwrap();
        }
        let mut app = app(library, temporary.path().to_path_buf());
        let script = "shot first\ntap 1236 66\ntap 1000 252\nshot sorted\nwait 60\nshot clock\n";
        let report = run(&mut app, script, temporary.path()).unwrap();
        assert!(report[0].contains("全畫面閃 1 次"), "{report:?}");
        assert_eq!(app.context().settings.sort, SortKey::Title, "選單第二項是書名");
        assert_eq!(Settings::load(temporary.path()).unwrap().sort, SortKey::Title, "設定有存檔");
        assert!(report[2].starts_with("clock: 更新 1 次"), "{report:?}");
        assert!(!report[2].contains("1440×"), "時鐘變了只送那一小塊：{report:?}");
        assert!(temporary.path().join("sorted.png").exists());
    }

    #[test]
    fn pen_strokes_on_a_pdf_are_saved_and_the_eraser_removes_them() {
        let temporary = tempfile::tempdir().unwrap();
        let library = temporary.path().join("書庫");
        fs::create_dir_all(&library).unwrap();
        fs::write(library.join("講義.pdf"), pdf::sample(2)).unwrap();
        let mut app = app(library, temporary.path().to_path_buf());
        let report =
            run(&mut app, "tap 700 200\nshot open\ndraw 400 600 900 700\nshot drawn\n", temporary.path()).unwrap();
        assert!(report[1].contains("全畫面閃 0 次"), "{report:?}");
        assert!(report[1].contains("更新") && !report[1].contains("1440×"), "筆畫只更新那一塊：{report:?}");
        let ink = || {
            fs::read_to_string(temporary.path().join("ink").read_dir().unwrap().next().unwrap().unwrap().path())
                .unwrap()
        };
        assert!(ink().contains("points"), "{}", ink());
        run(&mut app, "erase 650 650 650 650\n", temporary.path()).unwrap();
        assert!(!ink().contains("points"), "擦掉了：{}", ink());
    }

    #[test]
    fn power_sleeps_on_a_short_press_and_exits_when_held() {
        let temporary = tempfile::tempdir().unwrap();
        let library = temporary.path().join("書庫");
        fs::create_dir_all(&library).unwrap();
        let mut app = app(library, temporary.path().to_path_buf());
        run(&mut app, "press power\n", temporary.path()).unwrap();
        assert_eq!((app.platform().suspended, app.outcome()), (1, None));
        run(&mut app, "press power 3.5\n", temporary.path()).unwrap();
        assert_eq!((app.platform().suspended, app.outcome()), (1, Some(Outcome::Exit)));
    }

    #[test]
    fn taps_closer_than_the_interval_or_while_busy_are_dropped() {
        let temporary = tempfile::tempdir().unwrap();
        let library = temporary.path().join("書庫");
        fs::create_dir_all(&library).unwrap();
        let mut app = app(library, temporary.path().to_path_buf());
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
        let library = temporary.path().join("書庫");
        fs::create_dir_all(&library).unwrap();
        fs::write(library.join("講義.pdf"), pdf::sample(2)).unwrap();
        let mut app = app(library, temporary.path().to_path_buf());
        run(&mut app, "tap 700 200\n", temporary.path()).unwrap();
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

    #[test]
    fn script_errors_name_the_line() {
        let temporary = tempfile::tempdir().unwrap();
        let mut app = app(temporary.path().to_path_buf(), temporary.path().to_path_buf());
        let error = run(&mut app, "# 註解\n\ntap 1 x\n", temporary.path()).unwrap_err();
        assert!(error.starts_with("第 3 行"), "{error}");
    }
}
