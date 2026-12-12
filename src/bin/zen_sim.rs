//! 模擬器：`zen-sim --root <資料夾> [--font <字型>] --out <輸出> <腳本>`；設定、書、書目都在 `<資料夾>` 底下
//! （配置同 `Paths::under`）
//! 照操作腳本跑畫面，`shot` 的地方存 PNG，結束時印出每張截圖的螢幕更新範圍。
//! `zen-sim --samples <資料夾>` 只產生合成的書庫與書目（截圖與試用）。

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::{env, fs};

use zen::app::{App, Context, Platform};
use zen::data::paths::Paths;
use zen::render::text::Font;
use zen::sim::{Simulator, samples, script};
use zen::ui::home::Home;
use zen::ui::sleep;

#[derive(Debug, Default)]
struct Options {
    root: Option<PathBuf>,
    font: Option<PathBuf>,
    output: Option<PathBuf>,
    script: Option<PathBuf>,
    samples: Option<PathBuf>,
}

fn parse() -> Result<Options, String> {
    let mut options = Options::default();
    let mut arguments = env::args_os().skip(1);
    while let Some(argument) = arguments.next() {
        let mut value = || {
            arguments.next().map(PathBuf::from).ok_or_else(|| format!("{} 後面要接路徑", argument.to_string_lossy()))
        };
        match argument.to_str() {
            Some("--root") => options.root = Some(value()?),
            Some("--font") => options.font = Some(value()?),
            Some("--out") => options.output = Some(value()?),
            Some("--samples") => options.samples = Some(value()?),
            _ => options.script = Some(PathBuf::from(&argument)),
        }
    }
    Ok(options)
}

fn simulate() -> Result<Vec<String>, String> {
    let options = parse()?;
    if let Some(folder) = options.samples {
        samples::write_library(&folder)?;
        return Ok(vec![format!("書庫：{}", folder.display())]);
    }
    let usage = "用法：zen-sim --root <資料夾> [--font <字型>] --out <輸出> <腳本>";
    let (Some(root), Some(output), Some(script_path)) = (options.root, options.output, options.script) else {
        return Err(usage.to_owned());
    };
    let font = Font::load(&options.font.unwrap_or_else(|| PathBuf::from("assets/fonts/Iansui-Regular.ttf")))?;
    let script =
        fs::read_to_string(&script_path).map_err(|error| format!("讀不到 {}：{error}", script_path.display()))?;
    let simulator = Simulator::default();
    let context = Context::load(Paths::under(&root), font, simulator.unix_time());
    let mut app = App::new(simulator, context, Box::new(Home::default())).with_sleep_screen(sleep::draw);
    script::run(&mut app, &script, &output)
}

#[expect(clippy::disallowed_methods, reason = "zen-sim 是 Mac 上的開發工具，結果印在終端機；不在 Kobo 上執行")]
fn main() -> ExitCode {
    match simulate() {
        Ok(report) => {
            let mut out = io::stdout().lock();
            for line in report {
                let _ignored: io::Result<()> = writeln!(out, "{line}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            let _ignored: io::Result<()> = writeln!(io::stderr().lock(), "zen-sim：{error}");
            ExitCode::FAILURE
        }
    }
}
