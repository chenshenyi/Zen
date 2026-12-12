//! App 的定時工作：沒操作一段時間先關前光、再自動休眠、沒有輸入時什麼時候醒來。

use std::path::Path;
use std::time::Duration;

use super::{App, Context, Outcome, Platform};
use crate::data::paths::Paths;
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

#[test]
fn it_stands_by_between_page_turns_until_the_next_stage_or_input() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let mut app = started(root, 10);
    app.context.settings.light_off_after = 3;
    app.context.settings.standby_after = 5;
    let lines = run(&mut app, "idle 4\nidle 200\ntap 700 1000\nidle 10\nidle 700\n", root).unwrap();
    assert!(lines[0].contains("待機 0 次"), "還沒停手五秒：{}", lines[0]);
    assert!(lines[1].contains("定時醒來 2 次") && lines[1].contains("待機 2 次"), "待機到關前光、再待機：{}", lines[1]);
    assert!(lines[2].contains("待機 1 次"), "有輸入後重新算：{}", lines[2]);
    assert!(lines[3].contains("休眠"), "照樣休眠：{}", lines[3]);
    assert_eq!(app.platform().suspended, 1);
}

#[test]
fn it_does_not_stand_by_when_off_or_after_a_refusal() {
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let mut app = started(root, 10);
    run(&mut app, "wait 60\n", root).unwrap();
    assert_eq!(app.activity().standbys, 0, "0 是不待機");
    app.context.settings.standby_after = 5;
    app.standby_refused = true;
    assert!(app.next_wake() > 500.0, "核心拒絕過就不再為待機醒來");
}
