//! Zen：Kobo Sage 的電子書閱讀器（EPUB、PDF、手寫筆）。
//! `zen` 是裝置上的執行檔，`zen-sim` 在 Mac 上照操作腳本跑同一套畫面、輸出 PNG。

pub mod app;
pub mod base;
pub mod data;
pub mod device;
pub mod document;
pub mod input;
pub mod render;
pub mod sim;
pub mod ui;
