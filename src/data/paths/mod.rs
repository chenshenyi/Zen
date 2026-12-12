//! Zen 的資料放在哪：照 XDG Base Directory 規範。Kobo 上 `HOME` 是 `/mnt/onboard`，
//! 所以預設是 `/mnt/onboard/.config/zen/` 等以「.」開頭的資料夾，Kobo 不會掃描、不會匯入裡面的書。
//! 格式與位置見 `docs/formats.md`。

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::{fs, io};

const APPLICATION: &str = "zen";
/// 沒有 `HOME` 時的家目錄（Kobo 的使用者儲存空間）
pub const KOBO_HOME: &str = "/mnt/onboard";

/// Zen 的各個資料夾
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// 設定（`settings.toml`）
    pub config: PathBuf,
    /// 書庫資料（`library.json`、`progress/`、`ink/`）
    pub data: PathBuf,
    /// 書檔
    pub books: PathBuf,
    /// 可以整個刪掉、重建的東西（找書的快取）
    pub cache: PathBuf,
    /// 執行時的標記（`.reboot`、`.poweroff`、`.usb`）
    pub state: PathBuf,
}

impl Paths {
    /// 依環境變數決定：`XDG_*_HOME` 是絕對路徑時用它，否則用 `HOME` 底下的預設位置
    #[must_use]
    pub fn from_environment(lookup: impl Fn(&str) -> Option<OsString>) -> Self {
        let absolute = |name: &str| lookup(name).map(PathBuf::from).filter(|path| path.is_absolute());
        let home = absolute("HOME").unwrap_or_else(|| PathBuf::from(KOBO_HOME));
        let base = |name: &str, default: &[&str]| {
            absolute(name).unwrap_or_else(|| default.iter().fold(home.clone(), |path, part| path.join(part)))
        };
        let data = base("XDG_DATA_HOME", &[".local", "share"]).join(APPLICATION);
        Self {
            config: base("XDG_CONFIG_HOME", &[".config"]).join(APPLICATION),
            books: data.join("books"),
            data,
            cache: base("XDG_CACHE_HOME", &[".cache"]).join(APPLICATION),
            state: base("XDG_STATE_HOME", &[".local", "state"]).join(APPLICATION),
        }
    }

    /// 螢幕保護圖（Zen Management 放的 PNG、JPEG）：`<資料>/screensaver/`
    #[must_use]
    pub fn screensaver(&self) -> PathBuf {
        self.data.join("screensaver")
    }

    /// 全部放在 `root` 底下（模擬器與測試）
    #[must_use]
    pub fn under(root: &Path) -> Self {
        let data = root.join("data");
        Self {
            config: root.join("config"),
            books: data.join("books"),
            data,
            cache: root.join("cache"),
            state: root.join("state"),
        }
    }

    /// 建好所有資料夾；建不了的略過
    pub fn create(&self) {
        for folder in [&self.config, &self.data, &self.books, &self.cache, &self.state] {
            let _ignored: io::Result<()> = fs::create_dir_all(folder);
        }
    }

    /// 舊版把設定、進度、筆跡放在執行檔旁邊（`old`）：搬到新的位置。新位置已經有的不覆蓋；
    /// 舊的書單（`library.json`，只是找書的快取）刪掉
    pub fn migrate_from(&self, old: &Path) {
        let moves = [
            (old.join("settings.toml"), self.config.join("settings.toml")),
            (old.join("progress"), self.data.join("progress")),
            (old.join("ink"), self.data.join("ink")),
        ];
        for (from, to) in moves {
            if from.exists() {
                move_into(&from, &to);
            }
        }
        let index = old.join("library.json");
        if index.exists() {
            let _ignored: io::Result<()> = fs::remove_file(&index);
        }
    }
}

/// 把 `from` 搬到 `to`；`to` 是已經存在的資料夾時逐個搬進去，同名的不覆蓋（留在原處）
fn move_into(from: &Path, to: &Path) {
    if !to.exists() {
        if let Some(parent) = to.parent()
            && fs::create_dir_all(parent).is_err()
        {
            return;
        }
        let _ignored: io::Result<()> = fs::rename(from, to);
        return;
    }
    if !(from.is_dir() && to.is_dir()) {
        return;
    }
    let Ok(entries) = fs::read_dir(from) else { return };
    for entry in entries.flatten() {
        let target = to.join(entry.file_name());
        if !target.exists() {
            let _ignored: io::Result<()> = fs::rename(entry.path(), &target);
        }
    }
    let _ignored = fs::remove_dir(from);
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn paths(variables: &[(&str, &str)]) -> Paths {
        let map: HashMap<String, OsString> =
            variables.iter().map(|(name, value)| ((*name).to_owned(), OsString::from(value))).collect();
        Paths::from_environment(|name| map.get(name).cloned())
    }

    #[test]
    fn defaults_live_under_home_and_absolute_xdg_variables_win() {
        let kobo = paths(&[]);
        assert_eq!(kobo.config, Path::new("/mnt/onboard/.config/zen"));
        assert_eq!(kobo.books, Path::new("/mnt/onboard/.local/share/zen/books"));
        assert_eq!(kobo.cache, Path::new("/mnt/onboard/.cache/zen"));
        assert_eq!(kobo.state, Path::new("/mnt/onboard/.local/state/zen"));
        let custom = paths(&[("HOME", "/home/reader"), ("XDG_DATA_HOME", "/srv/data"), ("XDG_CACHE_HOME", "relative")]);
        assert_eq!(custom.data, Path::new("/srv/data/zen"));
        assert_eq!(custom.cache, Path::new("/home/reader/.cache/zen"), "相對路徑照規範忽略");
    }

    #[test]
    fn old_files_move_without_overwriting() {
        let temporary = tempfile::tempdir().unwrap();
        let old = temporary.path().join("old");
        fs::create_dir_all(old.join("progress")).unwrap();
        fs::write(old.join("settings.toml"), "font-size = 50.0\n").unwrap();
        fs::write(old.join("progress/a.json"), "舊的 a").unwrap();
        fs::write(old.join("progress/b.json"), "舊的 b").unwrap();
        fs::write(old.join("library.json"), "[]").unwrap();
        let paths = Paths::under(&temporary.path().join("new"));
        fs::create_dir_all(paths.data.join("progress")).unwrap();
        fs::write(paths.data.join("progress/a.json"), "新的 a").unwrap();
        paths.migrate_from(&old);
        assert_eq!(fs::read_to_string(paths.config.join("settings.toml")).unwrap(), "font-size = 50.0\n");
        assert_eq!(fs::read_to_string(paths.data.join("progress/a.json")).unwrap(), "新的 a", "不覆蓋");
        assert_eq!(fs::read_to_string(paths.data.join("progress/b.json")).unwrap(), "舊的 b");
        assert!(old.join("progress/a.json").exists(), "沒搬的留在原處");
        assert!(!old.join("library.json").exists());
    }

    /// 啟動腳本不留記錄：重新導向只能到 /dev（含 /dev/null）、/proc、/sys，也不用 tee、logger 或 .log 檔。
    /// 舊版留下的記錄檔只刪不寫（`rm -f …zen.log`）
    #[test]
    fn the_launch_script_keeps_no_log() {
        let script = include_str!("../../../packaging/kobo/zen.sh");
        for (number, line) in script.lines().enumerate().map(|(index, line)| (index + 1, line.trim())) {
            if line.starts_with('#') {
                continue;
            }
            assert!(!line.contains("tee ") && !line.contains("logger"), "第 {number} 行：{line}");
            assert!(!line.contains(".log") || line.starts_with("rm -f"), "第 {number} 行寫記錄檔：{line}");
            for (position, _) in line.match_indices('>') {
                let rest = line.get(position + 1..).unwrap_or_default().trim_start_matches(['>', ' ']);
                let allowed = ["&", "/dev/", "/proc/", "/sys/"].iter().any(|prefix| rest.starts_with(prefix));
                assert!(allowed, "第 {number} 行把輸出寫到檔案：{line}");
            }
        }
        assert!(script.contains("exec >/dev/null 2>&1"), "一開始就把輸出丟掉");
    }
}
