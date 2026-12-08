//! 找書：走過書檔資料夾（以「.」開頭的略過），算出每個檔的識別碼。
//! 識別碼要讀檔案開頭，記在快取（`<快取目錄>/scan.json`）：路徑、大小、修改時間都沒變的檔不重算。

use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use super::{Kind, identity};
use crate::base::log::warn;
use crate::base::storage::write_atomically;

const CACHE_FILE: &str = "scan.json";

/// 書檔資料夾裡的一個書檔
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Found {
    /// 相對於書檔資料夾，以「/」分隔
    pub path: String,
    pub size: u64,
    /// 檔案的修改時間（Unix 秒）
    pub modified: u64,
    pub id: String,
}

/// 走過 `root` 底下所有資料夾，回傳書檔的路徑、大小、修改時間（識別碼先空著），依路徑排序
fn walk(root: &Path) -> Vec<Found> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        // 讀不到的資料夾略過
        let Ok(entries) = fs::read_dir(&directory) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let Ok(metadata) = entry.metadata() else { continue };
            if metadata.is_dir() {
                pending.push(path);
            } else if Kind::from_path(&path).is_some() {
                let Ok(relative) = path.strip_prefix(root) else { continue };
                let parts: Vec<String> =
                    relative.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect();
                let modified = metadata
                    .modified()
                    .ok()
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |duration| duration.as_secs());
                found.push(Found { path: parts.join("/"), size: metadata.len(), modified, id: String::new() });
            }
        }
    }
    found.sort_by(|first, second| first.path.cmp(&second.path));
    found
}

/// 找出 `root` 裡的書並算好識別碼；用 `cache` 資料夾的快取，有變動時寫回
#[must_use]
pub fn scan(root: &Path, cache: &Path) -> Vec<Found> {
    let cache_file = cache.join(CACHE_FILE);
    let previous: Vec<Found> =
        fs::read(&cache_file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    let found: Vec<Found> = walk(root)
        .into_iter()
        .filter_map(|mut file| {
            let cached = previous.iter().find(|old| {
                old.path == file.path && old.size == file.size && old.modified == file.modified && !old.id.is_empty()
            });
            file.id = match cached {
                Some(old) => old.id.clone(),
                None => identity::of_file(&root.join(&file.path), file.size)
                    .map_err(|error| warn(&format!("讀不了 {}：{error}", file.path)))
                    .ok()?,
            };
            Some(file)
        })
        .collect();
    if found != previous {
        let written = serde_json::to_vec(&found).map_err(|error| error.to_string());
        if let Err(error) = written.and_then(|bytes| write_atomically(&cache_file, &bytes)) {
            warn(&format!("存不了找書的快取：{error}"));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_folders_and_other_files_are_skipped() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("小說")).unwrap();
        fs::create_dir_all(root.path().join(".藏起來")).unwrap();
        fs::write(root.path().join("小說/第一本.epub"), b"epub").unwrap();
        fs::write(root.path().join("講義.pdf"), b"pdf").unwrap();
        fs::write(root.path().join("筆記.txt"), b"txt").unwrap();
        fs::write(root.path().join(".藏起來/看不到.epub"), b"epub").unwrap();
        let cache = tempfile::tempdir().unwrap();
        let found = scan(root.path(), cache.path());
        let paths: Vec<&str> = found.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(paths, ["小說/第一本.epub", "講義.pdf"]);
        assert_eq!(found[0].id.len(), 16);
    }

    #[test]
    fn unchanged_files_reuse_the_cached_identity() {
        let root = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        fs::write(root.path().join("書.pdf"), b"content").unwrap();
        let first = scan(root.path(), cache.path());
        // 快取裡的識別碼改掉：檔案沒變就沿用快取，證明沒有重讀
        let mut cached = first;
        cached[0].id = "cached".to_owned();
        fs::write(cache.path().join(CACHE_FILE), serde_json::to_vec(&cached).unwrap()).unwrap();
        assert_eq!(scan(root.path(), cache.path())[0].id, "cached");
    }
}
