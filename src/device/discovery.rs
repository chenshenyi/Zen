//! 依功能找輸入裝置：讀 `/proc/bus/input/devices` 的文字（不碰硬體，Mac 上也能測）。
//! 每個裝置一段，以空行分隔；`N:` 是名稱、`H:` 列出 `eventN`、`B: KEY=`／`B: ABS=` 是支援的代碼位元圖，
//! 十六進位、以空白分成一個個 `long`（最高位的字在前，前導零省略）。格式見 `docs/hardware.md`「找輸入裝置」。

/// 一個輸入裝置
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    /// `/dev/input/` 底下的名稱，例如 `event1`
    pub event: String,
    keys: Vec<u64>,
    absolutes: Vec<u64>,
}

impl Device {
    #[must_use]
    pub fn has_key(&self, code: u16) -> bool {
        bit(&self.keys, code)
    }

    #[must_use]
    pub fn has_absolute(&self, code: u16) -> bool {
        bit(&self.absolutes, code)
    }

    #[must_use]
    pub fn path(&self) -> String {
        format!("/dev/input/{}", self.event)
    }
}

/// 位元圖第 `code` 位；`words` 已經換成低位的字在前、每個字 64 位元
fn bit(words: &[u64], code: u16) -> bool {
    let (word, offset) = (usize::from(code >> 6), u32::from(code & 63));
    words.get(word).is_some_and(|value| value >> offset & 1 == 1)
}

/// 核心印的位元圖（最高位的字在前、每個字 `word_bits` 位元）換成低位在前的 64 位元字
fn bitmap(text: &str, word_bits: u32) -> Vec<u64> {
    let mut bits = Vec::new();
    for (index, word) in text.split_whitespace().rev().enumerate() {
        let Ok(value) = u64::from_str_radix(word, 16) else { return Vec::new() };
        let base = u32::try_from(index).unwrap_or(u32::MAX).saturating_mul(word_bits);
        for offset in (0..word_bits).filter(|offset| value >> offset & 1 == 1) {
            let position = base.saturating_add(offset);
            let slot = usize::try_from(position >> 6).unwrap_or(usize::MAX);
            if slot >= bits.len() {
                bits.resize(slot.saturating_add(1), 0);
            }
            if let Some(target) = bits.get_mut(slot) {
                *target |= 1 << (position & 63);
            }
        }
    }
    bits
}

/// 解析 `/proc/bus/input/devices`；`word_bits` 是核心 `long` 的位元數（Sage 是 32）
#[must_use]
pub fn parse(text: &str, word_bits: u32) -> Vec<Device> {
    let mut devices = Vec::new();
    for block in text.split("\n\n") {
        let mut device = Device::default();
        for line in block.lines() {
            if let Some(name) = line.strip_prefix("N: Name=") {
                name.trim_matches('"').clone_into(&mut device.name);
            } else if let Some(handlers) = line.strip_prefix("H: Handlers=") {
                if let Some(event) = handlers.split_whitespace().find(|word| word.starts_with("event")) {
                    event.clone_into(&mut device.event);
                }
            } else if let Some(keys) = line.strip_prefix("B: KEY=") {
                device.keys = bitmap(keys, word_bits);
            } else if let Some(absolutes) = line.strip_prefix("B: ABS=") {
                device.absolutes = bitmap(absolutes, word_bits);
            }
        }
        if !device.event.is_empty() {
            devices.push(device);
        }
    }
    devices
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 合成的清單：一個觸控面板、一個翻頁鍵、一個電源鍵（32 位元核心的寫法）
    const LISTING: &str = "\
I: Bus=0019 Vendor=0000 Product=0000 Version=0000
N: Name=\"gpio-keys\"
H: Handlers=kbd event0
B: EV=3
B: KEY=6 0 0 0 0 0 0

I: Bus=0018 Vendor=0000 Product=0000 Version=0000
N: Name=\"touch panel\"
H: Handlers=event1
B: EV=b
B: KEY=1c00 0 0 0 0 0 0 0 0 0 0
B: ABS=6e18000 0

I: Bus=0019 Vendor=0000 Product=0000 Version=0000
N: Name=\"power key\"
H: Handlers=kbd event2
B: EV=3
B: KEY=100000 0 0 0
";

    #[test]
    fn finds_devices_by_what_they_report() {
        let devices = parse(LISTING, 32);
        let names: Vec<_> = devices.iter().map(|device| (device.name.as_str(), device.event.as_str())).collect();
        assert_eq!(names, [("gpio-keys", "event0"), ("touch panel", "event1"), ("power key", "event2")]);
        let [buttons, touch, power] = &*devices else { panic!("{devices:?}") };
        assert!(buttons.has_key(193) && buttons.has_key(194) && !buttons.has_key(116));
        assert!(touch.has_absolute(0x35) && touch.has_absolute(0x36) && touch.has_absolute(0x39));
        assert!(touch.has_key(330) && !touch.has_absolute(0x00));
        assert!(power.has_key(116) && !power.has_key(194));
        assert_eq!(touch.path(), "/dev/input/event1");
    }

    #[test]
    fn sixty_four_bit_words_and_garbage() {
        let devices = parse("N: Name=\"x\"\nH: Handlers=event3\nB: ABS=6e1800000000000\n", 64);
        assert!(devices[0].has_absolute(0x35));
        assert!(!parse("H: Handlers=event4\nB: KEY=zz\n", 32)[0].has_key(1));
        assert_eq!(parse("N: Name=\"no handler\"\n", 32), []);
    }
}
