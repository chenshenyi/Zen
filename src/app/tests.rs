//! App 的定時工作：沒操作一段時間自動休眠。

use std::path::Path;

use super::{App, Context, Platform};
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
