//! 錯誤與警告寫到標準錯誤（裝置上由啟動腳本導到記錄檔）。

use std::io::{self, Write};

pub fn warn(message: &str) {
    let _ignored: io::Result<()> = writeln!(io::stderr().lock(), "zen: {message}");
}
