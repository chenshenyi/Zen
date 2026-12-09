//! 量一段工作花的時間寫進記錄，找出哪一步慢。只在裝置上寫（模擬器與測試的輸出保持乾淨）；
//! 每種工作前幾次都寫，之後只寫慢的，平常翻頁不會一直寫記錄檔。

use std::fmt::{self, Write as _};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use super::log::warn;

/// 每種工作前幾次一律寫
const FIRST: u32 = 30;
/// 超過這個時間一律寫
const SLOW: Duration = Duration::from_millis(150);

/// 分段計時：`lap` 記下上一段到現在的時間，`report` 寫出總時間與各段
#[derive(Debug)]
pub struct Laps {
    started: Instant,
    last: Instant,
    parts: Vec<(&'static str, Duration)>,
}

impl Laps {
    #[must_use]
    pub fn start() -> Self {
        let now = Instant::now();
        Self { started: now, last: now, parts: Vec::new() }
    }

    pub fn lap(&mut self, name: &'static str) {
        let now = Instant::now();
        self.parts.push((name, now - self.last));
        self.last = now;
    }

    /// `count` 是這種工作的次數（每種工作一個 `static`）；`what` 要寫時才組成文字
    pub fn report(self, count: &AtomicU32, what: fmt::Arguments<'_>) {
        let total = self.started.elapsed();
        let index = count.fetch_add(1, Ordering::Relaxed);
        if !cfg!(target_os = "linux") || (index >= FIRST && total < SLOW) {
            return;
        }
        let mut line = format!("{what}：{} ms", total.as_millis());
        if !self.parts.is_empty() {
            let parts: Vec<String> =
                self.parts.iter().map(|(name, duration)| format!("{name} {}", duration.as_millis())).collect();
            let _infallible = write!(line, "（{}）", parts.join("、"));
        }
        warn(&line);
    }
}
