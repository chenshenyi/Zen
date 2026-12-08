//! 找書：走過書庫資料夾（以「.」開頭的資料夾略過，Kobo 的系統資料都在那裡），
//! 對照上次的清單決定哪些書要重新讀書名與作者。

use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use super::{Book, Kind, identity};
use crate::data::metadata;

/// 書庫資料夾裡的書檔：路徑（相對、以「/」分隔）、種類、大小、修改時間
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub path: String,
    pub kind: Kind,
    pub size: u64,
    pub modified: u64,
}

/// 走過 `root` 底下所有資料夾，依路徑排序
#[must_use]
pub fn find(root: &Path) -> Vec<Found> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(directory) = pending.pop() {
        // 讀不到的資料夾（權限、拔掉的記憶卡）略過
        let Ok(entries) = fs::read_dir(&directory) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            let Ok(metadata) = entry.metadata() else { continue };
            if metadata.is_dir() {
                pending.push(path);
            } else if let Some(kind) = Kind::from_path(&path) {
                let Ok(relative) = path.strip_prefix(root) else { continue };
                let parts: Vec<String> =
                    relative.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect();
                let modified = metadata
                    .modified()
                    .ok()
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |duration| duration.as_secs());
                found.push(Found { path: parts.join("/"), kind, size: metadata.len(), modified });
            }
        }
    }
    found.sort_by(|first, second| first.path.cmp(&second.path));
    found
}

/// 依資料夾目前的內容更新清單：檔案沒變沿用舊資料；內容相同但搬過（識別碼相同）沿用書名與加入時間；
/// 新的書讀書名與作者，加入時間記為 `now`
#[must_use]
pub fn refresh(root: &Path, previous: &[Book], now: u64) -> Vec<Book> {
    find(root)
        .into_iter()
        .filter_map(|file| {
            let unchanged = previous
                .iter()
                .find(|book| book.path == file.path && book.size == file.size && book.modified == file.modified);
            if let Some(book) = unchanged {
                return Some(book.clone());
            }
            let absolute = root.join(&file.path);
            let id = identity::of_file(&absolute, file.size).ok()?;
            let moved = previous.iter().find(|book| book.id == id);
            let (title, author, added) = moved.map_or_else(
                || {
                    let description = metadata::describe(&absolute, file.kind);
                    (description.title, description.author, now)
                },
                |book| (book.title.clone(), book.author.clone(), book.added),
            );
            Some(Book {
                id,
                path: file.path,
                kind: file.kind,
                title,
                author,
                size: file.size,
                modified: file.modified,
                added,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_folders_and_other_files_are_skipped() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("Books/小說")).unwrap();
        fs::create_dir_all(root.path().join(".kobo")).unwrap();
        fs::write(root.path().join("Books/小說/第一本.epub"), b"epub").unwrap();
        fs::write(root.path().join("Books/講義.pdf"), b"pdf").unwrap();
        fs::write(root.path().join("Books/筆記.txt"), b"txt").unwrap();
        fs::write(root.path().join(".kobo/藏起來.epub"), b"epub").unwrap();
        let paths: Vec<String> = find(root.path()).into_iter().map(|file| file.path).collect();
        assert_eq!(paths, ["Books/小說/第一本.epub", "Books/講義.pdf"]);
    }

    #[test]
    fn moved_books_keep_their_title_and_date() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("舊名.pdf"), b"same content").unwrap();
        let first = refresh(root.path(), &[], 100);
        assert_eq!(first[0].title, "舊名");
        let mut renamed = first.clone();
        renamed[0].title = "使用者看到的書名".to_owned();
        fs::rename(root.path().join("舊名.pdf"), root.path().join("新名.pdf")).unwrap();
        let second = refresh(root.path(), &renamed, 200);
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].path, "新名.pdf");
        assert_eq!((second[0].title.as_str(), second[0].added), ("使用者看到的書名", 100));
        assert_eq!(second[0].id, first[0].id);
    }
}
