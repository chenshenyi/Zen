//! 閱讀畫面上可以點的地方（`Target`）與分頁列的按鈕：設定裡的名稱對到圖示、文字與動作。

use crate::data::settings::{DEFAULT_TABS, MAX_TABS};
use crate::render::icons::Icon;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    Back,
    Bookmark,
    /// 鎖住觸控與手寫筆
    Lock,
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
    use super::*;
    use crate::data::settings::TABS;
    use crate::data::settings::schema::layout_options;

    /// Zen Management 的設定頁照 `packaging/kobo/settings-layout.toml` 列分頁列的按鈕：文字要跟這裡的一樣
    #[test]
    fn the_shipped_layout_labels_match_the_tabs() {
        let layout: toml::Table = include_str!("../../../packaging/kobo/settings-layout.toml").parse().unwrap();
        let items =
            layout["section"].as_array().unwrap().iter().flat_map(|section| section["item"].as_array().unwrap());
        let tabs = items.into_iter().find(|item| item["key"].as_str() == Some("tabs")).unwrap();
        let labels: Vec<(&str, &str)> = tabs["options"]
            .as_array()
            .unwrap()
            .iter()
            .map(|option| (option["value"].as_str().unwrap(), option["label"].as_str().unwrap()))
            .collect();
        let expected: Vec<(&str, &str)> =
            TABS.iter().map(|name| (*name, tab(name).map(|(_, label, _)| label).unwrap())).collect();
        assert_eq!(labels, expected, "settings-layout.toml 的 tabs 要照 tab() 的文字");
        assert_eq!(layout_options("tabs").len(), TABS.len());
    }
}
