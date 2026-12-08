//! 各畫面共用的東西：設定、書庫、字型、圖示、狀態列。

use std::path::PathBuf;

use super::platform::Status;
use crate::base::log::warn;
use crate::data::library::Library;
use crate::data::settings::Settings;
use crate::render::icons::Icons;
use crate::render::text::Font;

#[derive(Debug)]
pub struct Context {
    pub settings: Settings,
    /// 資料目錄（設定、書庫清單、進度）
    pub data: PathBuf,
    pub library: Library,
    pub font: Font,
    pub icons: Icons,
    pub status: Status,
    /// 現在的 Unix 時間（秒），每次重畫前更新
    pub now: u64,
}

impl Context {
    /// 讀設定與書庫；設定讀不到時用預設值並警告
    #[must_use]
    pub fn load(data: PathBuf, font: Font, now: u64) -> Self {
        let settings = Settings::load(&data).unwrap_or_else(|error| {
            warn(&error);
            Settings::default()
        });
        let library = Library::load(&settings.library, &data, now);
        let context = Self { settings, data, library, font, icons: Icons::default(), status: Status::default(), now };
        context.save_library();
        context
    }

    pub fn save_settings(&self) {
        if let Err(error) = self.settings.save(&self.data) {
            warn(&format!("存不了設定：{error}"));
        }
    }

    pub fn save_library(&self) {
        if let Err(error) = self.library.save_index(&self.data) {
            warn(&format!("存不了書庫清單：{error}"));
        }
    }

    /// 重新找書
    pub fn rescan(&mut self) {
        self.library = Library::load(&self.settings.library, &self.data, self.now);
        self.save_library();
    }
}
