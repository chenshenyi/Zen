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
        // 待機時一直睡到該醒來（沒有輸入）
        if let Some(left) = app.platform_mut().standing_by.take() {
            let until = (app.platform().elapsed + left).min(end);
            app.platform_mut().elapsed = until;
        }
    }
    let line = if app.platform().suspended == slept {
        app.activity().report(end, &format!("idle {seconds}"))
    } else {
        let asleep = app.platform().elapsed;
        format!(
            "{}；之後睡到結束",
            app.previous_activity().report(asleep, &format!("idle {seconds}，{asleep:.0} 秒休眠"))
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
mod tests;
