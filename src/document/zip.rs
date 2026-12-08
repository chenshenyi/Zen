//! ZIP 讀檔（EPUB 的外殼）：讀中央目錄，依名稱取出單一檔案。只支援不壓縮與 deflate。

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use miniz_oxide::inflate::decompress_to_vec_with_limit;

const END_SIGNATURE: u32 = 0x0605_4b50;
const CENTRAL_SIGNATURE: u32 = 0x0201_4b50;
const LOCAL_SIGNATURE: u32 = 0x0403_4b50;
/// 結尾記錄最長：22 位元組加上最長 65535 的註解
const END_SEARCH: usize = 22 + 0xFFFF;
/// 單一檔案解開後的上限，擋掉損壞或惡意的檔案
const MAX_SIZE: usize = 256 << 20;

#[derive(Debug, Clone, Copy)]
struct Entry {
    method: u16,
    compressed: usize,
    size: usize,
    header: usize,
}

#[derive(Debug)]
pub struct Archive {
    data: Vec<u8>,
    entries: HashMap<String, Entry>,
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn size_at(data: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32_at(data, at)?).ok()
}

impl Archive {
    /// # Errors
    /// 讀不到檔案或不是 ZIP 時回傳原因
    pub fn open(path: &Path) -> Result<Self, String> {
        let data = fs::read(path).map_err(|error| format!("讀不到 {}：{error}", path.display()))?;
        Self::from_bytes(data)
    }

    /// # Errors
    /// 不是 ZIP 時回傳原因
    pub fn from_bytes(data: Vec<u8>) -> Result<Self, String> {
        let entries = directory(&data).ok_or("不是 ZIP 檔，或中央目錄損壞")?;
        Ok(Self { data, entries })
    }

    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    /// 所有檔名
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.entries.keys().map(String::as_str)
    }

    /// 解開後的大小
    #[must_use]
    pub fn size(&self, name: &str) -> Option<usize> {
        self.entries.get(name).map(|entry| entry.size)
    }

    /// # Errors
    /// 沒有這個檔案、壓縮方式不支援或資料損壞時回傳原因
    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let entry = self.entries.get(name).ok_or_else(|| format!("EPUB 裡沒有 {name}"))?;
        let damaged = || format!("{name} 的資料損壞");
        if u32_at(&self.data, entry.header) != Some(LOCAL_SIGNATURE) {
            return Err(damaged());
        }
        let name_length = usize::from(u16_at(&self.data, entry.header + 26).ok_or_else(damaged)?);
        let extra_length = usize::from(u16_at(&self.data, entry.header + 28).ok_or_else(damaged)?);
        let start = entry.header + 30 + name_length + extra_length;
        let stored = self.data.get(start..start + entry.compressed).ok_or_else(damaged)?;
        match entry.method {
            0 => Ok(stored.to_vec()),
            8 => decompress_to_vec_with_limit(stored, entry.size.min(MAX_SIZE)).map_err(|_error| damaged()),
            method => Err(format!("{name} 用了不支援的壓縮方式 {method}")),
        }
    }

    /// 讀成文字（UTF-8，去掉 BOM；不合法的位元組換成替代字元）
    ///
    /// # Errors
    /// 同 `read`
    pub fn read_text(&self, name: &str) -> Result<String, String> {
        let bytes = self.read(name)?;
        let text = String::from_utf8_lossy(&bytes);
        Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_owned())
    }
}

fn directory(data: &[u8]) -> Option<HashMap<String, Entry>> {
    let search_from = data.len().saturating_sub(END_SEARCH);
    let end = (search_from..data.len().saturating_sub(21)).rev().find(|at| u32_at(data, *at) == Some(END_SIGNATURE))?;
    let count = usize::from(u16_at(data, end + 10)?);
    let mut at = size_at(data, end + 16)?;
    let mut entries = HashMap::with_capacity(count);
    for _ in 0..count {
        if u32_at(data, at)? != CENTRAL_SIGNATURE {
            return None;
        }
        let name_length = usize::from(u16_at(data, at + 28)?);
        let extra_length = usize::from(u16_at(data, at + 30)?);
        let comment_length = usize::from(u16_at(data, at + 32)?);
        let name = String::from_utf8_lossy(data.get(at + 46..at + 46 + name_length)?).into_owned();
        let entry = Entry {
            method: u16_at(data, at + 10)?,
            compressed: size_at(data, at + 20)?,
            size: size_at(data, at + 24)?,
            header: size_at(data, at + 42)?,
        };
        entries.insert(name, entry);
        at += 46 + name_length + extra_length + comment_length;
    }
    Some(entries)
}

/// 測試用：把檔案包成 ZIP（第一個不壓縮，其他 deflate）
///
/// # Panics
/// 檔案大於 4 GiB 時
fn word(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn half(value: usize) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

/// 組一個 ZIP（第一個檔不壓縮、其餘 deflate）：給測試與模擬器的合成書用
#[must_use]
pub fn build(files: &[(&str, &[u8])]) -> Vec<u8> {
    use miniz_oxide::deflate::compress_to_vec;
    let mut output = Vec::new();
    let mut central = Vec::new();
    for (position, (name, content)) in files.iter().enumerate() {
        let (method, stored) = if position == 0 { (0_u16, content.to_vec()) } else { (8, compress_to_vec(content, 6)) };
        let header = word(output.len());
        let name_length = half(name.len());
        let sizes = [word(stored.len()), word(content.len())];
        output.extend(LOCAL_SIGNATURE.to_le_bytes());
        output.extend([20, 0, 0, 0]);
        output.extend(method.to_le_bytes());
        output.extend([0; 8]);
        output.extend(sizes[0].to_le_bytes());
        output.extend(sizes[1].to_le_bytes());
        output.extend(name_length.to_le_bytes());
        output.extend([0, 0]);
        output.extend(name.as_bytes());
        output.extend(&stored);
        central.extend(CENTRAL_SIGNATURE.to_le_bytes());
        central.extend([20, 0, 20, 0, 0, 0]);
        central.extend(method.to_le_bytes());
        central.extend([0; 8]);
        central.extend(sizes[0].to_le_bytes());
        central.extend(sizes[1].to_le_bytes());
        central.extend(name_length.to_le_bytes());
        central.extend([0; 12]);
        central.extend(header.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let offset = word(output.len());
    let count = half(files.len());
    let length = word(central.len());
    output.extend(&central);
    output.extend(END_SIGNATURE.to_le_bytes());
    output.extend([0; 4]);
    output.extend(count.to_le_bytes());
    output.extend(count.to_le_bytes());
    output.extend(length.to_le_bytes());
    output.extend(offset.to_le_bytes());
    output.extend([0, 0]);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_and_deflated_files_come_back_intact() {
        let long = "第一章　很長的內文。".repeat(200);
        let archive =
            Archive::from_bytes(build(&[("mimetype", b"application/epub+zip"), ("OEBPS/一.xhtml", long.as_bytes())]))
                .unwrap();
        assert_eq!(archive.read("mimetype").unwrap(), b"application/epub+zip");
        assert_eq!(archive.read_text("OEBPS/一.xhtml").unwrap(), long);
        assert_eq!(archive.size("OEBPS/一.xhtml"), Some(long.len()));
        assert!(archive.read("沒有.xhtml").is_err());
        assert!(Archive::from_bytes(b"not a zip".to_vec()).is_err());
    }
}
