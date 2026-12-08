//! 錯誤與警告寫到標準錯誤（裝置上由啟動腳本導到記錄檔）。
//! 裝置上每寫一行就 `fsync`：強制關機時沒寫回的記錄檔在 FAT 上會變成別的檔案的舊資料。

use std::io::{self, Write};

pub fn warn(message: &str) {
    let mut stderr = io::stderr().lock();
    let _ignored: io::Result<()> = writeln!(stderr, "zen: {message}");
    #[cfg(target_os = "linux")]
    sync_stderr();
}

#[cfg(target_os = "linux")]
#[expect(unsafe_code, reason = "fsync 是 C 介面")]
fn sync_stderr() {
    // SAFETY: 標準錯誤的檔案描述子一直開著；不是一般檔案時 fsync 回傳錯誤，忽略
    let _ignored = unsafe { libc::fsync(libc::STDERR_FILENO) };
}
