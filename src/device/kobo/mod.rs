//! Kobo Sage 的平台：螢幕、輸入、前光、電池、時鐘、休眠。只在 Linux 上編譯。

pub mod display;
pub mod input;
pub mod power;

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use display::Display;

use crate::app::{Platform, Refresh, Status};
use crate::base::geometry::Rect;
use crate::base::numeric::signed;
use crate::data::settings::Light;
use crate::input::Input;
use crate::render::graphics::Canvas;

/// 醒來後這段時間內的輸入丟掉（喚醒用的電源鍵不要再讓它睡回去）
const WAKE_QUIET: Duration = Duration::from_millis(1500);

#[derive(Debug)]
pub struct Kobo {
    display: Display,
    /// 驅動的旋轉值（直式是 1），輸入執行緒共用
    rotation: Arc<AtomicU8>,
    light: Light,
    inputs: Receiver<Input>,
}

/// 設定的方向（0 直式，順時針）換成驅動的旋轉值
const fn driver_rotation(rotation: u8) -> u8 {
    (rotation + 1) % 4
}

impl Kobo {
    /// # Errors
    /// 開不了螢幕時回傳原因
    pub fn open() -> Result<Self, String> {
        let display = Display::open()?;
        let rotation = Arc::new(AtomicU8::new(driver_rotation(0)));
        let (sender, inputs) = mpsc::channel();
        input::spawn(&sender, &rotation, (signed(display.width), signed(display.height)));
        Ok(Self { display, rotation, light: Light::default(), inputs })
    }

    /// 等下一個輸入，最多 `timeout`
    #[must_use]
    pub fn next(&self, timeout: Duration) -> Option<Input> {
        self.inputs.recv_timeout(timeout).ok()
    }
}

impl Platform for Kobo {
    fn size(&self) -> (usize, usize) {
        if self.rotation.load(Ordering::Relaxed) % 2 == 1 {
            (self.display.width, self.display.height)
        } else {
            (self.display.height, self.display.width)
        }
    }

    fn present(&mut self, canvas: &Canvas, rect: Rect, refresh: Refresh) {
        let rotation = self.rotation.load(Ordering::Relaxed);
        self.display.present(canvas, rect, refresh, rotation);
    }

    fn rotate(&mut self, rotation: u8) {
        self.rotation.store(driver_rotation(rotation % 4), Ordering::Relaxed);
    }

    fn set_light(&mut self, light: Light) {
        self.light = light;
        power::set_light(light);
    }

    fn status(&self) -> Status {
        power::status()
    }

    fn unix_time(&self) -> u64 {
        power::unix_time()
    }

    fn suspend(&mut self) {
        power::suspend(self.light);
        let woke = Instant::now();
        while woke.elapsed() < WAKE_QUIET {
            let _dropped: Option<Input> = self.next(WAKE_QUIET.saturating_sub(woke.elapsed()));
        }
    }
}
