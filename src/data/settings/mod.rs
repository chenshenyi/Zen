//! 設定：`<設定目錄>/settings.toml`。沒有檔案或欄位時用預設值；寫回時整個檔案重新產生。

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::base::storage::write_atomically;

mod filter;
#[cfg(test)]
pub mod schema;
pub use filter::{Filter, UNSET, shown};

pub const FILE_NAME: &str = "settings.toml";
/// 格式錯誤的設定檔改名成這個留著（見 `Settings::load`）
pub const BROKEN_FILE_NAME: &str = "settings.toml.bad";

/// 書庫依什麼排序
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SortBy {
    /// 最近打開的在前
    #[default]
    Recent,
    /// 最新加入的在前
    Added,
    /// 檔名
    File,
    /// 一個自訂欄位（`Sort::field`）
    Field,
}

/// 書庫的排序：依什麼、哪個欄位、是否反過來
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "kebab-case", from = "SortInput")]
pub struct Sort {
    pub by: SortBy,
    /// `by` 是 `field` 時的欄位名稱
    pub field: String,
    pub descending: bool,
}

impl Sort {
    #[must_use]
    pub fn field(name: &str) -> Self {
        Self { by: SortBy::Field, field: name.to_owned(), descending: false }
    }

    /// 給人看的名稱
    #[must_use]
    pub fn label(&self) -> String {
        let name = match self.by {
            SortBy::Recent => "最近閱讀",
            SortBy::Added => "加入時間",
            SortBy::File => "檔名",
            SortBy::Field => self.field.as_str(),
        };
        if self.descending { format!("{name}（反序）") } else { name.to_owned() }
    }
}

/// 舊版的 `sort = "recent"` 也讀得懂：書名、作者變成同名的欄位
#[derive(Deserialize)]
#[serde(untagged)]
enum SortInput {
    Name(String),
    Table {
        #[serde(default)]
        by: SortBy,
        #[serde(default)]
        field: String,
        #[serde(default)]
        descending: bool,
    },
}

impl From<SortInput> for Sort {
    fn from(input: SortInput) -> Self {
        match input {
            SortInput::Table { by, field, descending } => Self { by, field, descending },
            SortInput::Name(name) => match name.as_str() {
                "added" => Self { by: SortBy::Added, ..Self::default() },
                "title" => Self::field("書名"),
                "author" => Self::field("作者"),
                _ => Self::default(),
            },
        }
    }
}

/// 首頁列什麼
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum View {
    /// 整個書庫（排序、篩選）
    #[default]
    Library,
    /// 演出清單（照場次與曲序）
    Setlist,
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
    /// EPUB 內文字級（像素，300 DPI）
    pub font_size: f32,
    /// 行高（字級的倍數）：同一段自動換行的行與行
    pub line_height: f32,
    /// 段距（字級的倍數）：換行符（段落結尾、`<br>`）之後多空的距離
    pub paragraph_spacing: f32,
    /// EPUB 直排：由上往下、由右往左，往左翻下一頁
    pub vertical: bool,
    /// EPUB 頁面四周的留白（像素）
    pub margin: i32,
    /// 手寫筆的粗細（像素）
    pub pen_width: f32,
    /// 翻幾頁做一次全畫面重刷（0 不做）
    pub full_refresh_every: u32,
    /// EPUB 沒有圖片的頁只用黑白：翻頁改用較快、驅動時間較短的更新
    pub mono_text: bool,
    pub light: Light,
    pub view: View,
    pub sort: Sort,
    pub filter: Filter,
    /// 螢幕方向：0 直式，1～3 順時針轉 90 度的倍數
    pub rotation: u8,
    /// 多久沒操作自動休眠（分鐘，0 不自動休眠）
    pub sleep_after: u32,
    /// 省電模式：閱讀時不預先準備（PDF 不在背景畫下一頁、EPUB 不先排下一章），翻到才做
    pub power_saving: bool,
    /// 休眠後多久沒人叫醒就關機（小時，0 不關機）
    pub power_off_after: u32,
    /// 多久沒操作先關前光（分鐘，0 不關）；有輸入就開回來。比 `sleep_after` 長就等於不關
    pub light_off_after: u32,
    /// 停手幾秒後淺睡（秒，0 不淺睡）
    pub standby_after: u32,
    /// 閱讀時下方分頁列的按鈕，由左到右（`TABS` 裡的名稱；不認得的略過，沒有認得的就用預設）
    pub tabs: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            font_size: 44.0,
            line_height: 1.6,
            paragraph_spacing: 0.0,
            vertical: false,
            margin: 80,
            pen_width: 4.0,
            full_refresh_every: 8,
            mono_text: false,
            light: Light::default(),
            view: View::default(),
            sort: Sort::default(),
            filter: Filter::default(),
            rotation: 0,
            sleep_after: 10,
            power_off_after: 24,
            power_saving: false,
            light_off_after: 0,
            standby_after: 0,
            tabs: DEFAULT_TABS.iter().map(|tab| (*tab).to_owned()).collect(),
        }
    }
}

/// 分頁列可放的按鈕：目錄、書籤清單、顯示調整、燈光調整、旋轉（順時針 90 度）、翻轉（180 度）、跳轉
pub const TABS: [&str; 7] = ["contents", "bookmarks", "display", "light", "rotate", "flip", "jumps"];
pub const DEFAULT_TABS: [&str; 6] = ["contents", "bookmarks", "display", "light", "rotate", "jumps"];
/// 分頁列最多幾個按鈕（直式時每個至少 240 像素寬）
pub const MAX_TABS: usize = 6;
pub const FONT_SIZES: [f32; 7] = [32.0, 36.0, 40.0, 44.0, 50.0, 56.0, 64.0];
/// 顯示調整可選的行高、段距與留白
pub const LINE_HEIGHTS: [f32; 6] = [1.2, 1.4, 1.6, 1.8, 2.0, 2.4];
pub const PARAGRAPH_SPACINGS: [f32; 6] = [0.0, 0.25, 0.5, 0.75, 1.0, 1.5];
pub const MARGINS: [i32; 6] = [40, 60, 80, 100, 130, 160];
/// 翻幾頁全畫面重刷（0 不做）
pub const REFRESH_EVERY: [u32; 5] = [0, 4, 8, 12, 20];
pub const PEN_WIDTHS: [f32; 5] = [2.0, 3.0, 4.0, 6.0, 9.0];

impl Settings {
    /// 讀設定；檔案不存在時用預設值
    ///
    /// 格式錯誤時把原檔改名成 `settings.toml.bad` 留著：之後存設定會整份重新產生，
    /// 不改名的話使用者手寫的內容就被預設值蓋掉了。
    ///
    /// # Errors
    /// 檔案存在但讀不到或格式錯誤時回傳原因
    pub fn load(directory: &Path) -> Result<Self, String> {
        let path = directory.join(FILE_NAME);
        match fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).map_err(|error| {
                let kept = directory.join(BROKEN_FILE_NAME);
                let note = match fs::rename(&path, &kept) {
                    Ok(()) => format!("原檔改名成 {}", kept.display()),
                    Err(rename) => format!("原檔改名失敗（{rename}），之後存設定會蓋掉它"),
                };
                format!("{} 格式錯誤，先用預設值；{note}：{error}", path.display())
            }),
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
        assert_eq!(settings.sort, Sort::default());
        settings.sort = Sort { descending: true, ..Sort::field("集數") };
        settings.filter = Filter::one("書櫃", "小說");
        settings.filter.toggle("作者", "某某");
        settings.save(directory).unwrap();
        assert_eq!(Settings::load(directory).unwrap(), settings);
    }

    #[test]
    fn broken_file_is_kept_aside_instead_of_overwritten() {
        let temporary = tempfile::tempdir().unwrap();
        let directory = temporary.path();
        let broken = "font-size = \"大\"\n# 自己寫的註解\n";
        fs::write(directory.join(FILE_NAME), broken).unwrap();
        let error = Settings::load(directory).unwrap_err();
        assert!(error.contains(BROKEN_FILE_NAME), "{error}");
        Settings::default().save(directory).unwrap();
        assert_eq!(fs::read_to_string(directory.join(BROKEN_FILE_NAME)).unwrap(), broken);
        assert_eq!(Settings::load(directory).unwrap(), Settings::default());
    }

    #[test]
    fn old_sort_names_still_load() {
        let temporary = tempfile::tempdir().unwrap();
        fs::write(temporary.path().join(FILE_NAME), "sort = \"author\"\nlibrary = \"/mnt/onboard\"\n").unwrap();
        let settings = Settings::load(temporary.path()).unwrap();
        assert_eq!(settings.sort, Sort::field("作者"));
        assert_eq!(settings.sort.label(), "作者");
        assert!(!settings.filter.is_active());
    }
}
