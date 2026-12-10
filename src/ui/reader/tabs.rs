//! 閱讀畫面上可以點的地方（`Target`）與分頁列的按鈕：設定裡的名稱對到圖示、文字與動作。

use crate::data::settings::{DEFAULT_TABS, MAX_TABS};
use crate::render::icons::Icon;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    Back,
    Bookmark,
    Progress,
    Contents,
    Bookmarks,
    Display,
    Light,
    Rotate,
    Flip,
    /// 進入標記模式；標記模式的分頁列：確認、取消
    Jumps,
    ConfirmMark,
    CancelMark,
    /// 頁尾的跳轉標記（第幾個）
    Jump(usize),
}

/// 分頁列的一個按鈕
pub(super) type Tab = (Icon, &'static str, Target);

const fn tab(name: &str) -> Option<Tab> {
    Some(match name.as_bytes() {
        b"contents" => (Icon::Contents, "目錄", Target::Contents),
        b"bookmarks" => (Icon::BookmarkFilled, "書籤", Target::Bookmarks),
        b"display" => (Icon::TextSize, "顯示調整", Target::Display),
        b"light" => (Icon::Light, "燈光調整", Target::Light),
        b"rotate" => (Icon::Rotate, "旋轉", Target::Rotate),
        b"flip" => (Icon::Flip, "翻轉", Target::Flip),
        b"jumps" => (Icon::Jump, "跳轉", Target::Jumps),
        _ => return None,
    })
}

/// 設定裡的分頁列（`tabs`）：不認得的與重複的略過、最多 `MAX_TABS` 個；一個都沒有時用預設
pub(super) fn configured_tabs(names: &[String]) -> Vec<Tab> {
    let mut tabs: Vec<Tab> = Vec::new();
    for found in names.iter().filter_map(|name| tab(name.trim())) {
        if tabs.len() < MAX_TABS && !tabs.iter().any(|(_, _, target)| *target == found.2) {
            tabs.push(found);
        }
    }
    if tabs.is_empty() {
        return DEFAULT_TABS.iter().filter_map(|name| tab(name)).collect();
    }
    tabs
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;
    use crate::data::settings::TABS;

    /// 分頁列可選的按鈕清單（`packaging/kobo/tabs.toml`，裝在 `.adds/zen/tabs.toml`）：
    /// Zen Management 照這份列選項與預設，不自己寫死。改了 `TABS`、名稱或預設就要更新那個檔（測試會比對）
    fn choices_file() -> String {
        let quoted = |names: &[&str]| names.iter().map(|name| format!("\"{name}\"")).collect::<Vec<_>>().join(", ");
        let mut entries = String::new();
        for (name, label) in TABS.iter().filter_map(|name| tab(name).map(|(_, label, _)| (name, label))) {
            let _infallible = write!(entries, "\n[[tab]]\nname = \"{name}\"\nlabel = \"{label}\"\n");
        }
        format!(
            "# 閱讀時下方分頁列可放的按鈕，由 Zen 的 src/ui/reader/tabs.rs 產生（測試會比對）。\n\
             # Zen Management 照這份列選項：name 寫進 settings.toml 的 tabs，label 是畫面上的文字。\n\
             version = 1\nmax = {MAX_TABS}\ndefault = [{}]\n{entries}",
            quoted(&DEFAULT_TABS)
        )
    }

    #[test]
    fn the_shipped_choices_file_matches_the_tabs() {
        let shipped = include_str!("../../../packaging/kobo/tabs.toml");
        assert_eq!(shipped, choices_file(), "packaging/kobo/tabs.toml 要照 choices_file() 更新");
        assert!(TABS.iter().all(|name| tab(name).is_some()), "每個 TABS 都要有按鈕");
    }
}
