//! App 的定時工作：沒操作一段時間先關前光、再自動休眠、沒有輸入時什麼時候醒來。

use std::fs;
use std::path::Path;
use std::time::Duration;

use super::{App, Context, Outcome, Platform, Standby};
use crate::base::geometry::Point;
use crate::data::paths::Paths;
use crate::document::pdf;
use crate::input::Button;
use crate::input::{Input, Phase};
use crate::render::text::Font;
use crate::sim::Simulator;
use crate::sim::script::run;
use crate::ui::home::Home;

fn started(root: &Path, sleep_after: u32) -> App<Simulator> {
    let font = Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
    let simulator = Simulator::default();
    let mut context = Context::load(Paths::under(root), font, simulator.unix_time());
    context.settings.sleep_after = sleep_after;
    App::new(simulator, context, Box::new(Home::default()))
}

#[test]
fn it_sleeps_after_the_set_minutes_without_input() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let mut app = started(root, 10);
    run(&mut app, "wait 300\ntap 700 1000\nwait 590\n", root).unwrap();
    assert_eq!(app.platform().suspended, 0, "點過之後重新算");
    run(&mut app, "wait 20\n", root).unwrap();
    assert_eq!(app.platform().suspended, 1, "十分鐘沒操作");
    run(&mut app, "wait 300\n", root).unwrap();
    assert_eq!(app.platform().suspended, 1, "醒來後重新算");
    let mut never = started(root, 0);
    run(&mut never, "wait 100000\n", root).unwrap();
    assert_eq!(never.platform().suspended, 0, "0 是不自動休眠");
}

#[test]
fn wakes_only_when_sleep_is_due_not_for_the_clock() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let mut app = started(root, 10);
    run(&mut app, "wait 15\n", root).unwrap();
    assert!((app.next_wake() - 585.0).abs() < 0.3, "書庫有時鐘也不為換分鐘醒來，等到該休眠：{}", app.next_wake());
    let mut soon = started(root, 1);
    run(&mut soon, "wait 50\ntap 700 1000\nwait 50\n", root).unwrap();
    let wake = soon.next_wake();
    assert!((wake - 10.0).abs() < 0.3, "休眠在點了之後一分鐘：{wake}");
    let never = started(root, 0);
    assert!(never.next_wake().is_infinite(), "不自動休眠時沒有要醒來的事");
    assert_eq!(never.next_wait(), Duration::MAX);
}

#[test]
fn it_powers_off_after_sleeping_too_long_without_being_woken() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let mut app = started(root, 10);
    app.context.settings.power_off_after = 2;
    app.platform_mut().sleeps_for = 3600.0;
    run(&mut app, "press power\n", root).unwrap();
    assert_eq!(app.outcome(), None, "睡一小時就被叫醒");
    app.platform_mut().sleeps_for = 3.0 * 3600.0;
    run(&mut app, "press power\n", root).unwrap();
    assert_eq!(app.outcome(), Some(Outcome::PowerOff), "叫醒之後重新算，睡滿兩小時就關機");
    let mut never = started(root, 10);
    never.context.settings.power_off_after = 0;
    never.platform_mut().sleeps_for = 1e9;
    run(&mut never, "press power\n", root).unwrap();
    assert_eq!(never.outcome(), None, "0 是不關機");
}

#[test]
fn the_front_light_goes_off_before_sleeping_and_comes_back_on_input() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let mut app = started(root, 10);
    app.context.settings.light_off_after = 3;
    run(&mut app, "wait 170\n", root).unwrap();
    assert!(app.platform().light.on, "還沒到三分鐘");
    let wake = app.next_wake();
    assert!(wake <= 10.5, "關燈的時間到了要醒來：{wake}");
    run(&mut app, "wait 20\n", root).unwrap();
    assert!(!app.platform().light.on, "三分鐘沒操作先關前光");
    assert!(app.context.settings.light.on, "設定沒改");
    assert_eq!(app.platform().suspended, 0);
    run(&mut app, "tap 700 1000\n", root).unwrap();
    assert!(app.platform().light.on, "一碰就開回來");
    run(&mut app, "wait 200\nwait 450\n", root).unwrap();
    assert_eq!(app.platform().suspended, 1, "十分鐘沒操作照樣休眠");
    assert!(app.platform().light.on, "醒來照設定開燈");
}

fn finger(app: &mut App<Simulator>, id: i32, phase: Phase, point: Point) {
    let time = app.platform().elapsed;
    app.input(Input::Touch { id, phase, point, time });
}

/// 書庫右上角的主選單
const MENU: Point = Point::new(1374, 66);

#[test]
fn a_finger_still_down_when_falling_asleep_does_not_block_touches_after_waking() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let mut app = started(root, 10);
    finger(&mut app, 1, Phase::Down, Point::new(700, 1000));
    // 抬起在休眠時丟掉了
    run(&mut app, "press power\nwait 1\n", root).unwrap();
    finger(&mut app, 2, Phase::Down, MENU);
    finger(&mut app, 2, Phase::Up, MENU);
    assert_eq!(app.stack.len(), 2, "點得開主選單");
}

#[test]
fn a_lift_dropped_by_the_palm_guard_does_not_block_later_touches() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let mut app = started(root, 10);
    finger(&mut app, 1, Phase::Down, Point::new(700, 1000));
    let time = app.platform().elapsed;
    app.input(Input::Pen { phase: Phase::Down, point: Point::new(10, 1000), pressure: 0.5, time });
    finger(&mut app, 1, Phase::Up, Point::new(700, 1000));
    run(&mut app, "wait 2\n", root).unwrap();
    finger(&mut app, 2, Phase::Down, MENU);
    finger(&mut app, 2, Phase::Up, MENU);
    assert_eq!(app.stack.len(), 2, "點得開主選單");
}

/// 打開合成的 PDF、叫出上方列、點鎖頭
fn locked(root: &Path) -> App<Simulator> {
    let library = Paths::under(root).books;
    fs::create_dir_all(&library).unwrap();
    fs::write(library.join("講義.pdf"), pdf::sample(3)).unwrap();
    let mut app = started(root, 10);
    run(&mut app, "tap 700 200\ntap 700 1000\ntap 1242 66\n", root).unwrap();
    assert!(app.context.touch_locked);
    app
}

#[test]
fn a_locked_screen_ignores_touch_and_pen_but_not_page_buttons() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let mut app = locked(root);
    app.platform_mut().presents.clear();
    run(&mut app, "tap 1300 1000\ntap 700 1000\nswipe 1200 900 200 900\ndraw 400 600 900 700\n", root).unwrap();
    assert_eq!(app.platform().presents.len(), 0, "畫面完全沒動");
    assert!(!app.context.handwriting, "筆不會進入手寫模式");
    run(&mut app, "press forward\n", root).unwrap();
    assert_eq!(app.platform().presents.len(), 1, "翻頁鍵照常");
    assert!(app.context.touch_locked);
}

#[test]
fn a_short_power_press_unlocks_instead_of_sleeping() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let mut app = locked(root);
    run(&mut app, "press power\n", root).unwrap();
    assert!(!app.context.touch_locked);
    assert_eq!(app.platform().suspended, 0, "這一下只解鎖");
    run(&mut app, "tap 1300 1000\nwait 1\npress power\n", root).unwrap();
    assert_eq!(app.platform().suspended, 1, "解鎖後照常休眠");
}

#[test]
fn falling_asleep_unlocks_and_a_resting_palm_does_not_keep_it_awake() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let mut app = locked(root);
    run(&mut app, "wait 590\ntap 700 1000\nwait 20\n", root).unwrap();
    assert_eq!(app.platform().suspended, 1, "鎖定中的觸控不算操作");
    assert!(!app.context.touch_locked);
}

#[test]
fn a_palm_that_never_stops_moving_still_lets_it_sleep() {
    let temporary = tempfile::tempdir().unwrap();
    let mut app = locked(temporary.path());
    for _ in 0..1300 {
        app.platform_mut().elapsed += 0.5;
        let time = app.platform().elapsed;
        app.inputs([Input::Touch { id: 1, phase: Phase::Move, point: Point::new(700, 1000), time }]);
    }
    assert_eq!(app.platform().suspended, 1);
}

#[test]
fn it_sleeps_when_the_cover_closes_not_when_it_opens() {
    let temporary = tempfile::tempdir().unwrap();
    let mut app = started(temporary.path(), 10);
    let cover = |target: &mut App<Simulator>, pressed| {
        let time = target.platform().elapsed;
        target.input(Input::Button { button: Button::Cover, pressed, time });
    };
    cover(&mut app, false);
    assert_eq!(app.platform().suspended, 0, "打開皮套不休眠");
    cover(&mut app, true);
    assert_eq!(app.platform().suspended, 1, "闔上就休眠");
}

/// 時間到了才呼叫 `tick`（跟裝置的事件迴圈一樣），回傳那時的經過秒數
fn next_tick(app: &mut App<Simulator>) -> f64 {
    let wait = app.next_wake();
    app.platform_mut().elapsed += wait;
    let at = app.platform().elapsed;
    app.tick();
    at
}

fn dozing(root: &Path, standby_after: u32) -> App<Simulator> {
    let mut app = started(root, 10);
    app.context.settings.standby_after = standby_after;
    app
}

#[test]
fn standby_is_off_unless_set() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let mut app = dozing(root, 0);
    run(&mut app, "wait 700\n", root).unwrap();
    assert_eq!(app.platform().dozes.len(), 0);
}

#[test]
fn it_dozes_after_a_pause_with_an_alarm_for_the_next_stage() {
    let temporary = tempfile::tempdir().unwrap();
    let mut app = dozing(temporary.path(), 4);
    app.context.settings.light_off_after = 3;
    let start = app.platform().elapsed;
    assert!((next_tick(&mut app) - start - 4.0).abs() < 0.1, "停手四秒");
    assert_eq!(app.platform().dozes.len(), 1);
    let limit = app.platform().dozes[0].unwrap();
    assert!((limit - 176.0).abs() < 0.1, "鬧鐘響在該關前光的時候：{limit}");
    assert_eq!(app.platform().suspended, 0);
    next_tick(&mut app);
    assert!(!app.platform().light.on, "鬧鐘響了照樣關前光");
    next_tick(&mut app);
    let next = app.platform().dozes[1].unwrap();
    assert!(next < 420.0 && next > 410.0, "下一個鬧鐘是休眠：{next}");
    next_tick(&mut app);
    assert_eq!(app.platform().suspended, 1, "十分鐘照樣休眠");
}

#[test]
fn input_starts_the_pause_again_and_is_handled() {
    let temporary = tempfile::tempdir().unwrap();
    let mut app = dozing(temporary.path(), 4);
    next_tick(&mut app);
    finger(&mut app, 1, Phase::Down, MENU);
    finger(&mut app, 1, Phase::Up, MENU);
    assert_eq!(app.stack.len(), 2, "叫醒的那一下照常處理");
    assert!((app.next_wake() - 4.0).abs() < 0.1, "從這次輸入重新算：{}", app.next_wake());
}

#[test]
fn refusals_back_off_until_the_next_input() {
    let temporary = tempfile::tempdir().unwrap();
    let mut app = dozing(temporary.path(), 4);
    app.platform_mut().standby = Standby::Refused;
    next_tick(&mut app);
    for expected in [2.0, 4.0, 8.0, 16.0, 32.0, 60.0, 60.0] {
        assert!((app.next_wake() - expected).abs() < 0.1, "{expected}：{}", app.next_wake());
        next_tick(&mut app);
    }
    assert_eq!(app.activity().refused, 8);
    finger(&mut app, 1, Phase::Down, Point::new(700, 1000));
    assert!((app.next_wake() - 4.0).abs() < 0.1);
}

#[test]
fn a_machine_without_standby_is_asked_only_once() {
    let temporary = tempfile::tempdir().unwrap();
    let mut app = dozing(temporary.path(), 4);
    app.platform_mut().standby = Standby::Unsupported;
    next_tick(&mut app);
    finger(&mut app, 1, Phase::Down, Point::new(700, 1000));
    next_tick(&mut app);
    assert_eq!(app.platform().dozes.len(), 1);
    assert_eq!(app.platform().suspended, 1, "照舊只等休眠");
}

#[test]
fn it_does_not_doze_while_handwriting_or_holding_power() {
    let temporary = tempfile::tempdir().unwrap();
    let mut app = dozing(temporary.path(), 4);
    app.context.handwriting = true;
    assert!(app.next_wake() > 500.0, "手寫模式只等休眠：{}", app.next_wake());
    app.context.handwriting = false;
    let time = app.platform().elapsed;
    app.input(Input::Button { button: Button::Power, pressed: true, time });
    assert!(app.next_wake() > 500.0, "電源鍵按著：{}", app.next_wake());
}
