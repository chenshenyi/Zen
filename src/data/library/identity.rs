//! 書的識別碼：檔案大小加上開頭 64 KiB 的 FNV-1a 雜湊（16 個十六進位字元）。
//! 只讀開頭，大的 PDF 也很快；同一本書改名或搬到別的資料夾，識別碼不變。

use std::fs::File;
use std::io::Read;
use std::path::Path;

const SAMPLE: u64 = 64 * 1024;
const OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0000_0100_0000_01b3;

fn fnv1a(hash: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(hash, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(PRIME))
}

/// # Errors
/// 讀不到檔案時回傳原因
pub fn of_file(path: &Path, size: u64) -> Result<String, String> {
    let mut sample = Vec::new();
    File::open(path)
        .and_then(|file| file.take(SAMPLE).read_to_end(&mut sample))
        .map_err(|error| format!("讀不到 {}：{error}", path.display()))?;
    Ok(of_bytes(&sample, size))
}

#[must_use]
pub fn of_bytes(sample: &[u8], size: u64) -> String {
    format!("{:016x}", fnv1a(fnv1a(OFFSET_BASIS, &size.to_le_bytes()), sample))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_identity_depends_on_size_and_content() {
        assert_eq!(of_bytes(b"", 0), "a8c7f832281a39c5");
        assert_ne!(of_bytes(b"abc", 3), of_bytes(b"abd", 3));
        assert_ne!(of_bytes(b"abc", 3), of_bytes(b"abc", 4), "內容開頭一樣、大小不同");
        assert_eq!(of_bytes(b"abc", 3).len(), 16);
    }
}
