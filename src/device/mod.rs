//! Kobo Sage 的硬體：輸入事件解碼（各平台都編譯、可測），與只在 Linux 上的驅動（`kobo`）。

pub mod events;
#[cfg(target_os = "linux")]
pub mod kobo;
