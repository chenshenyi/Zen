//! 模擬器：在 Mac 上照操作腳本跑同一套畫面，螢幕內容存成 PNG。
//! 只記下實際「送到螢幕」的部分，漏送的更新在截圖上看得出來。

pub mod samples;
pub mod script;

use crate::app::{Platform, Refresh, Standby, Status, Woke};
use crate::base::geometry::Rect;
use crate::base::numeric::{f32_from_f64, floor};
use crate::data::settings::Light;
use crate::input::Seconds;
use crate::render::graphics::Canvas;

/// Sage 直式的寬高
pub const WIDTH: usize = 1440;
pub const HEIGHT: usize = 1920;
/// 模擬器的起始時間：Unix 秒與當地時間 09:41
const START: u64 = 1_800_000_000;
const START_MINUTES: u32 = 9 * 60 + 41;

#[derive(Debug)]
pub struct Simulator {
    rotation: u8,
    display: Canvas,
    /// 上次截圖後送到螢幕的區塊
    pub presents: Vec<(Rect, Refresh)>,
    pub light: Light,
    /// 腳本開始後經過的秒數
    pub elapsed: f64,
    pub suspended: u32,
    /// 最後一次休眠時螢幕上的內容
    pub asleep: Option<Canvas>,
    /// 每次休眠睡多久才有人叫醒（秒）；超過時限就照時限醒來
    pub sleeps_for: Seconds,
    /// 螢幕驅動的手寫模式開著
    pub handwriting: bool,
    /// 每次淺睡交給它的時限
    pub dozes: Vec<Option<Seconds>>,
    /// 淺睡的結果
    pub standby: Standby,
}

impl Default for Simulator {
    fn default() -> Self {
        Self {
            rotation: 0,
            display: Canvas::new(WIDTH, HEIGHT, u8::MAX),
            presents: Vec::new(),
            light: Light::default(),
            elapsed: 0.0,
            suspended: 0,
            asleep: None,
            sleeps_for: 0.0,
            handwriting: false,
            dozes: Vec::new(),
            standby: Standby::Slept,
        }
    }
}

impl Simulator {
    /// 螢幕上現在的內容
    #[must_use]
    pub const fn display(&self) -> &Canvas {
        &self.display
    }

    fn elapsed_seconds(&self) -> u64 {
        u64::try_from(floor(f32_from_f64(self.elapsed)).max(0)).unwrap_or(0)
    }
}

impl Platform for Simulator {
    fn size(&self) -> (usize, usize) {
        if self.rotation.is_multiple_of(2) { (WIDTH, HEIGHT) } else { (HEIGHT, WIDTH) }
    }

    fn present(&mut self, canvas: &Canvas, rect: Rect, refresh: Refresh) {
        if (self.display.width(), self.display.height()) != (canvas.width(), canvas.height()) {
            self.display = Canvas::new(canvas.width(), canvas.height(), u8::MAX);
        }
        self.display.copy_rect(canvas, rect);
        self.presents.push((rect, refresh));
    }

    fn rotate(&mut self, rotation: u8) {
        self.rotation = rotation % 4;
    }

    fn set_light(&mut self, light: Light) {
        self.light = light;
    }

    fn status(&self) -> Status {
        let minutes = START_MINUTES + u32::try_from(self.elapsed_seconds().div_euclid(60)).unwrap_or(0);
        let hour = u8::try_from(minutes.div_euclid(60) % 24).unwrap_or(0);
        let minute = u8::try_from(minutes % 60).unwrap_or(0);
        Status { battery: Some(82), charging: false, clock: Some((hour, minute)) }
    }

    fn unix_time(&self) -> u64 {
        START + self.elapsed_seconds()
    }

    fn now(&self) -> Seconds {
        self.elapsed
    }

    fn set_handwriting(&mut self, on: bool) {
        self.handwriting = on;
    }

    /// 睡到鬧鐘響；沒有時限時當作馬上醒來
    fn standby(&mut self, limit: Option<Seconds>) -> Standby {
        self.dozes.push(limit);
        if self.standby == Standby::Slept {
            self.elapsed += limit.unwrap_or(0.0);
        }
        self.standby
    }

    fn suspend(&mut self, limit: Option<Seconds>) -> Woke {
        self.suspended += 1;
        self.asleep = Some(self.display.clone());
        if let Some(limit) = limit.filter(|limit| *limit <= self.sleeps_for) {
            self.elapsed += limit;
            return Woke::Timeout;
        }
        self.elapsed += self.sleeps_for;
        Woke::User
    }
}
