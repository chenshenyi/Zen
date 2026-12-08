//! 各畫面共用的東西：設定、書庫、字型、圖示、狀態列。

use super::platform::Status;
use crate::base::log::warn;
use crate::data::library::Library;
use crate::data::paths::Paths;
use crate::data::settings::Settings;
use crate::render::icons::Icons;
use crate::render::text::Font;

#[derive(Debug)]
pub struct Context {
    pub settings: Settings,
    /// 設定、書庫、快取、記錄檔的資料夾
    pub paths: Paths,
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
    pub fn load(paths: Paths, font: Font, now: u64) -> Self {
        paths.create();
        let settings = Settings::load(&paths.config).unwrap_or_else(|error| {
            warn(&error);
            Settings::default()
        });
        let library = Library::load(&paths);
        Self { settings, paths, library, font, icons: Icons::default(), status: Status::default(), now }
    }

    pub fn save_settings(&self) {
        if let Err(error) = self.settings.save(&self.paths.config) {
            warn(&format!("存不了設定：{error}"));
        }
    }

    /// 重新找書、重讀書目
    pub fn rescan(&mut self) {
        self.library = Library::load(&self.paths);
    }
}
