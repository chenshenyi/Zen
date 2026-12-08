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
    /// 手寫模式：只收手寫筆，觸控完全不理，按翻頁鍵結束（App 管）
    pub handwriting: bool,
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
        Self {
            settings,
            paths,
            library,
            font,
            icons: Icons::default(),
            status: Status::default(),
            now,
            handwriting: false,
        }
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

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;
    use crate::data::settings::Sort;

    /// 舊版（設定與書單放在執行檔旁）第一次換成新版：搬過去、讀得懂、找得到書
    #[test]
    fn first_start_after_the_old_layout() {
        let temporary = tempfile::tempdir().unwrap();
        let old = temporary.path().join("adds-zen");
        fs::create_dir_all(old.join("progress")).unwrap();
        fs::write(
            old.join("settings.toml"),
            "library = \"/mnt/onboard\"\nfont-size = 44.0\nsort = \"recent\"\nrotation = 0\n\n[light]\non = true\nbrightness = 30\n",
        )
        .unwrap();
        fs::write(old.join("library.json"), r#"[{"id": "a", "path": "Books/x.epub", "kind": "epub", "title": "x"}]"#)
            .unwrap();
        fs::write(old.join("progress/a.json"), r#"{"fraction": 0.5, "opened": 3}"#).unwrap();
        let paths = Paths::under(&temporary.path().join("home"));
        paths.create();
        paths.migrate_from(&old);
        fs::write(paths.books.join("書.pdf"), b"%PDF").unwrap();
        let font = Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
        let context = Context::load(paths, font, 0);
        assert_eq!(context.settings.sort, Sort::default());
        assert_eq!(context.settings.light.brightness, 30);
        assert_eq!(context.library.books.len(), 1);
        assert!(context.paths.data.join("progress/a.json").exists());
    }
}
