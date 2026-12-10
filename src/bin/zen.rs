//! 裝置上的執行檔：由 `zen.sh` 在停掉 Kobo 原本的系統後啟動。字型在執行檔旁邊（`/mnt/onboard/.adds/zen/`），
//! 設定與書庫照 XDG 放在 `/mnt/onboard/.config/zen/` 等處（`data::paths`）；舊版放在執行檔旁邊的資料第一次啟動時搬過去。
//! 結束時若要重新開機，在記錄檔的資料夾留下 `.reboot` 給啟動腳本（要關機時留下 `.poweroff`）；要連線到電腦時留下 `.usb`，
//! 並把螢幕換成「已連線到電腦」（啟動腳本分享完儲存空間再開 Zen）。啟動腳本有話要說時（例如連線失敗）
//! 放在環境變數 `ZEN_NOTICE`（標題與說明以換行分開），一開始就顯示。

use std::io::{self, Write};
use std::process::ExitCode;

#[cfg(target_os = "linux")]
fn run() -> Result<(), String> {
    use std::env;
    use std::fs;
    use std::time::Duration;

    use zen::app::{App, Context, Outcome, Platform};
    use zen::data::paths::Paths;
    use zen::device::kobo::Kobo;
    use zen::render::text::Font;
    use zen::ui::home::Home;
    use zen::ui::overlays::notice::Notice;
    use zen::ui::overlays::usb::{self, UsbPrompt};
    use zen::ui::sleep;

    let executable = env::current_exe().map_err(|error| format!("找不到執行檔的位置：{error}"))?;
    let home = executable.parent().ok_or("執行檔沒有上層資料夾")?.to_path_buf();
    let font = Font::load(&home.join("fonts").join("Iansui-Regular.ttf"))?;
    let paths = Paths::from_environment(|name| env::var_os(name));
    paths.create();
    paths.migrate_from(&home);
    let state = paths.state.clone();
    let platform = Kobo::open()?;
    let context = Context::load(paths, font, platform.unix_time());
    let mut app = App::new(platform, context, Box::new(Home::default()))
        .with_sleep_screen(sleep::draw)
        .with_usb_prompt(UsbPrompt::boxed);
    if let Some(notice) = env::var("ZEN_NOTICE").ok().filter(|notice| !notice.trim().is_empty()) {
        let (title, detail) = notice.split_once('\n').unwrap_or((&notice, ""));
        app.show(Box::new(Notice::new(title, detail)));
    }
    let outcome = loop {
        if let Some(outcome) = app.outcome() {
            break outcome;
        }
        // 沒有輸入時只在時鐘換分鐘或該休眠時醒來（`App::next_wake`）
        let batch = app.platform().next_batch(Duration::from_secs_f64(app.next_wake()));
        if batch.is_empty() {
            app.tick();
        } else {
            app.inputs(batch);
        }
    };
    match outcome {
        Outcome::Reboot => {
            fs::write(state.join(".reboot"), b"").map_err(|error| format!("寫不了重新開機的標記：{error}"))?;
        }
        Outcome::ShareUsb => {
            fs::write(state.join(".usb"), b"").map_err(|error| format!("寫不了連線到電腦的標記：{error}"))?;
            app.paint(usb::connected);
        }
        Outcome::PowerOff => {
            fs::write(state.join(".poweroff"), b"").map_err(|error| format!("寫不了關機的標記：{error}"))?;
            app.paint(sleep::powered_off);
        }
        Outcome::Exit => {}
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn run() -> Result<(), String> {
    Err("zen 只能在 Kobo 上執行；在 Mac 上請用 zen-sim".to_owned())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ignored: io::Result<()> = writeln!(io::stderr().lock(), "zen：{error}");
            ExitCode::FAILURE
        }
    }
}
