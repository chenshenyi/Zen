//! 模擬器：`zen-sim --library <書庫> [--data <資料>] [--font <字型>] --out <輸出> <腳本>`
//! 照操作腳本跑畫面，`shot` 的地方存 PNG，結束時印出每張截圖的螢幕更新範圍。
//! `zen-sim --samples <資料夾>` 只產生合成的書庫（截圖與試用）。

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::{env, fs};

use zen::app::{App, Context, Platform};
use zen::data::settings::{self, Settings};
use zen::render::text::Font;
use zen::sim::{Simulator, samples, script};
use zen::ui::home::Home;
use zen::ui::sleep;

#[derive(Debug, Default)]
struct Options {
    library: Option<PathBuf>,
    data: Option<PathBuf>,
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
            Some("--library") => options.library = Some(value()?),
            Some("--data") => options.data = Some(value()?),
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
    let usage = "用法：zen-sim --library <書庫> [--data <資料>] [--font <字型>] --out <輸出> <腳本>";
    let (Some(library), Some(output), Some(script_path)) = (options.library, options.output, options.script) else {
        return Err(usage.to_owned());
    };
    let data = options.data.unwrap_or_else(|| output.join("data"));
    fs::create_dir_all(&data).map_err(|error| format!("建不了 {}：{error}", data.display()))?;
    let settings_file = data.join(settings::FILE_NAME);
    if !settings_file.exists() {
        let settings = Settings { library, ..Settings::default() };
        settings.save(&data)?;
    }
    let font = Font::load(&options.font.unwrap_or_else(|| PathBuf::from("assets/fonts/Iansui-Regular.ttf")))?;
    let script =
        fs::read_to_string(&script_path).map_err(|error| format!("讀不到 {}：{error}", script_path.display()))?;
    let simulator = Simulator::default();
    let context = Context::load(data, font, simulator.unix_time());
    let mut app = App::new(simulator, context, Box::new(Home::default())).with_sleep_screen(sleep::draw);
    script::run(&mut app, &script, &output)
}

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
