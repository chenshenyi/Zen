//! 寫檔：先寫同目錄的暫存檔、fsync，再 rename 取代，寫到一半斷電也不會留下半個檔案。

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

/// # Errors
/// 建立目錄、寫入或取代失敗時回傳原因（含檔名）
pub fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("建立 {} 失敗：{error}", parent.display()))?;
    }
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".part");
    let temporary = Path::new(&temporary);
    let result = File::create(temporary)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .and_then(|()| fs::rename(temporary, path));
    result.map_err(|error| {
        let _ignored = fs::remove_file(temporary);
        format!("寫入 {} 失敗：{error}", path.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writing_replaces_the_file_and_leaves_no_temporary() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("nested/state.json");
        write_atomically(&path, b"one").unwrap();
        write_atomically(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        assert!(!directory.path().join("nested/state.json.part").exists());
    }
}
