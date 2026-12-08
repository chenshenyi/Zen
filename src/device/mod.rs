//! Kobo Sage 的硬體：輸入裝置的尋找、事件解碼與醒來的判斷（各平台都編譯、可測），與只在 Linux 上的驅動（`kobo`）。

pub mod discovery;
pub mod events;
#[cfg(target_os = "linux")]
pub mod kobo;
pub mod wake;
