//! 設定：`<資料目錄>/settings.toml`。沒有檔案或欄位時用預設值；寫回時整個檔案重新產生。

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::base::storage::write_atomically;

pub const FILE_NAME: &str = "settings.toml";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SortKey {
    /// 最近打開的在前
    #[default]
    Recent,
    Title,
    Author,
    /// 最新加入的在前
    Added,
}

impl SortKey {
    pub const ALL: [Self; 4] = [Self::Recent, Self::Title, Self::Author, Self::Added];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Recent => "最近閱讀",
            Self::Title => "書名",
            Self::Author => "作者",
            Self::Added => "加入時間",
        }
    }
}

/// 前光：亮度 0～100、色溫 0～10（0 最冷）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Light {
    pub on: bool,
    pub brightness: u8,
    pub warmth: u8,
}

impl Default for Light {
    fn default() -> Self {
        Self { on: true, brightness: 30, warmth: 3 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Settings {
    /// 找書的資料夾（含子資料夾；以「.」開頭的資料夾略過）
    pub library: PathBuf,
    /// EPUB 內文字級（像素，300 DPI）
    pub font_size: f32,
    /// 行高（字級的倍數）
    pub line_height: f32,
    /// EPUB 頁面四周的留白（像素）
    pub margin: i32,
    /// 手寫筆的粗細（像素）
    pub pen_width: f32,
    /// 翻幾頁做一次全畫面重刷（0 不做）
    pub full_refresh_every: u32,
    pub light: Light,
    pub sort: SortKey,
    /// 螢幕方向：0 直式，1～3 順時針轉 90 度的倍數
    pub rotation: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            library: PathBuf::from("/mnt/onboard"),
            font_size: 44.0,
            line_height: 1.6,
            margin: 80,
            pen_width: 4.0,
            full_refresh_every: 8,
            light: Light::default(),
            sort: SortKey::default(),
            rotation: 0,
        }
    }
}

pub const FONT_SIZES: [f32; 7] = [32.0, 36.0, 40.0, 44.0, 50.0, 56.0, 64.0];
pub const PEN_WIDTHS: [f32; 5] = [2.0, 3.0, 4.0, 6.0, 9.0];

impl Settings {
    /// 讀設定；檔案不存在時用預設值
    ///
    /// # Errors
    /// 檔案存在但讀不到或格式錯誤時回傳原因
    pub fn load(directory: &Path) -> Result<Self, String> {
        let path = directory.join(FILE_NAME);
        match fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).map_err(|error| format!("{} 格式錯誤：{error}", path.display())),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(format!("讀不到 {}：{error}", path.display())),
        }
    }

    /// # Errors
    /// 寫入失敗時回傳原因
    pub fn save(&self, directory: &Path) -> Result<(), String> {
        let text = toml::to_string_pretty(self).map_err(|error| error.to_string())?;
        write_atomically(&directory.join(FILE_NAME), text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_fields_take_defaults_and_settings_round_trip() {
        let temporary = tempfile::tempdir().unwrap();
        let directory = temporary.path();
        fs::write(directory.join(FILE_NAME), "font-size = 50.0\n[light]\nwarmth = 7\n").unwrap();
        let mut settings = Settings::load(directory).unwrap();
        assert!((settings.font_size - 50.0).abs() < f32::EPSILON);
        assert_eq!(settings.light, Light { warmth: 7, ..Light::default() });
        assert_eq!(settings.sort, SortKey::Recent);
        settings.sort = SortKey::Author;
        settings.save(directory).unwrap();
        assert_eq!(Settings::load(directory).unwrap(), settings);
    }
}
