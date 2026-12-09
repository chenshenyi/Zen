//! 輸入事件的解碼（不碰硬體，Mac 上也能測）：Linux `input_event` 的位元組、觸控面板座標轉螢幕座標、
//! multi-touch protocol B 的觸點追蹤、筆的懸停與短暫斷線接回、按鍵代碼。格式見 `docs/hardware.md`。

use crate::base::geometry::Point;
use crate::base::numeric::{f32_from_i32, round};
use crate::input::{Button, Input, Phase, Seconds};

pub const EV_SYN: u16 = 0x00;
pub const EV_KEY: u16 = 0x01;
pub const EV_ABS: u16 = 0x03;
const SYN_REPORT: u16 = 0;
const ABS_MT_SLOT: u16 = 0x2f;
pub const ABS_MT_POSITION_X: u16 = 0x35;
pub const ABS_MT_POSITION_Y: u16 = 0x36;
const ABS_MT_TOOL_TYPE: u16 = 0x37;
const ABS_MT_TRACKING_ID: u16 = 0x39;
const ABS_MT_PRESSURE: u16 = 0x3a;
const TOOL_PEN: i32 = 1;
const SLOTS: usize = 10;
/// 筆離開後這麼短的時間內、這麼近的地方（約 8 公釐，寫得快時 0.1 秒會移動好幾公釐）又碰到，當成同一筆畫
const PEN_REJOIN_TIME: Seconds = 0.1;
const PEN_REJOIN_DISTANCE: i64 = 96;
/// 壓力的滿值（面板回報的範圍，只用來換成 0～1）
const PRESSURE_MAX: f32 = 4096.0;
/// `struct input_event` 在 32 位元 ARM 上的大小
pub const EVENT_SIZE: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RawEvent {
    pub time: Seconds,
    pub kind: u16,
    pub code: u16,
    pub value: i32,
}

/// 解一筆 `input_event`：秒（i32）、微秒（i32）、type（u16）、code（u16）、value（i32），小端序
#[must_use]
pub fn parse(bytes: &[u8; EVENT_SIZE]) -> RawEvent {
    let [s0, s1, s2, s3, u0, u1, u2, u3, t0, t1, c0, c1, v0, v1, v2, v3] = *bytes;
    let seconds = i32::from_le_bytes([s0, s1, s2, s3]);
    let micros = i32::from_le_bytes([u0, u1, u2, u3]);
    RawEvent {
        time: f64::from(seconds) + f64::from(micros) / 1_000_000.0,
        kind: u16::from_le_bytes([t0, t1]),
        code: u16::from_le_bytes([c0, c1]),
        value: i32::from_le_bytes([v0, v1, v2, v3]),
    }
}

/// 面板座標轉螢幕座標；`rotation` 是驅動的旋轉值（直式是 1），寬高是目前方向的。
/// `scale` 把面板的 X、Y 換成螢幕像素（面板範圍跟螢幕一樣時是 1）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub rotation: u8,
    pub width: i32,
    pub height: i32,
    pub scale: (f32, f32),
}

/// 面板的最大值換成像素的倍率：`0..=maximum` 對到 `0..pixels`；讀不到範圍（0 或負）時是 1
#[must_use]
pub fn scale(maximum: i32, pixels: i32) -> f32 {
    if maximum <= 0 { 1.0 } else { f32_from_i32(pixels - 1) / f32_from_i32(maximum) }
}

impl Transform {
    #[must_use]
    pub const fn apply(self, raw_x: i32, raw_y: i32) -> Point {
        let (raw_x, raw_y) = (round(f32_from_i32(raw_x) * self.scale.0), round(f32_from_i32(raw_y) * self.scale.1));
        let (mut x, mut y) = if self.rotation % 2 == 1 { (raw_y, raw_x) } else { (raw_x, raw_y) };
        if self.rotation == 0 || self.rotation == 1 {
            x = self.width - 1 - x;
        }
        if self.rotation == 0 || self.rotation == 3 {
            y = self.height - 1 - y;
        }
        Point::new(x, y)
    }
}

/// 這一組報告裡觸點的變化
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Change {
    #[default]
    None,
    Started,
    Moved,
    Lifted,
}

#[derive(Debug, Clone, Copy, Default)]
struct Slot {
    id: i32,
    x: i32,
    y: i32,
    tool: i32,
    pressure: i32,
    /// 這次接觸回報過壓力（沒回報過的面板不能用壓力判斷懸停）
    pressure_seen: bool,
    active: bool,
    change: Change,
    /// 筆已經送出「落下」、還沒「抬起」
    inking: bool,
}

impl Slot {
    /// 筆尖真的碰到螢幕：壓力 0 是懸停（筆靠近螢幕但沒碰到，面板照樣回報位置）
    fn pen_touching(&self) -> bool {
        self.active && self.change != Change::Lifted && (!self.pressure_seen || self.pressure > 0)
    }
}

/// 追蹤觸點；每收到一組（`SYN_REPORT`）就產生手指或筆的事件
#[derive(Debug, Clone)]
pub struct Touches {
    slots: [Slot; SLOTS],
    current: usize,
    /// 筆剛離開：先不送「抬起」，等看看會不會馬上接回
    pending_pen_up: Option<(Point, Seconds)>,
}

impl Default for Touches {
    fn default() -> Self {
        Self { slots: [Slot::default(); SLOTS], current: 0, pending_pen_up: None }
    }
}

impl Touches {
    /// 送進一筆觸控裝置的事件
    pub fn feed(&mut self, event: RawEvent, transform: Transform, output: &mut Vec<Input>) {
        match (event.kind, event.code) {
            (EV_ABS, ABS_MT_SLOT) => self.current = usize::try_from(event.value).unwrap_or(0).min(SLOTS - 1),
            (EV_ABS, code) => self.absolute(code, event.value),
            (EV_SYN, SYN_REPORT) => self.report(event.time, transform, output),
            (EV_KEY, _) => {
                if let Some(input) = key(event, false) {
                    output.push(input);
                }
            }
            _ => {}
        }
    }

    fn absolute(&mut self, code: u16, value: i32) {
        let Some(slot) = self.slots.get_mut(self.current) else { return };
        match code {
            ABS_MT_TRACKING_ID if value < 0 => {
                if slot.active {
                    slot.change = Change::Lifted;
                }
            }
            ABS_MT_TRACKING_ID => {
                *slot = Slot {
                    id: value,
                    active: true,
                    change: Change::Started,
                    pressure: 0,
                    pressure_seen: false,
                    ..*slot
                };
            }
            ABS_MT_POSITION_X | ABS_MT_POSITION_Y => {
                if code == ABS_MT_POSITION_X {
                    slot.x = value;
                } else {
                    slot.y = value;
                }
                if slot.change == Change::None {
                    slot.change = Change::Moved;
                }
            }
            ABS_MT_TOOL_TYPE => slot.tool = value,
            ABS_MT_PRESSURE => {
                slot.pressure = value;
                slot.pressure_seen = true;
            }
            _ => {}
        }
    }

    /// 有還沒定案的筆（抬起後等著看會不會接回）：讀輸入的執行緒要定時醒來 `flush`；沒有時就一直等到有輸入
    #[must_use]
    pub const fn waiting(&self) -> bool {
        self.pending_pen_up.is_some()
    }

    /// 時間到了還沒接回的筆，送出「抬起」
    pub fn flush(&mut self, now: Seconds, output: &mut Vec<Input>) {
        if let Some((point, time)) = self.pending_pen_up
            && now - time > PEN_REJOIN_TIME
        {
            self.pending_pen_up = None;
            output.push(Input::Pen { phase: Phase::Up, point, pressure: 0.0, time });
        }
    }

    fn report(&mut self, time: Seconds, transform: Transform, output: &mut Vec<Input>) {
        self.flush(time, output);
        for slot in &mut self.slots {
            let point = transform.apply(slot.x, slot.y);
            let pen = slot.tool == TOOL_PEN;
            let pressure = (f32_from_i32(slot.pressure) / PRESSURE_MAX).clamp(0.0, 1.0);
            if pen {
                // 筆依「碰到沒有」換算：懸停時不畫，壓下去才落筆
                let touching = slot.pen_touching();
                let phase = match (slot.inking, touching) {
                    (false, true) => Some(Phase::Down),
                    (true, false) => Some(Phase::Up),
                    (true, true) if slot.change != Change::None => Some(Phase::Move),
                    (true | false, _) => None,
                };
                slot.inking = touching;
                if let Some(phase) = phase {
                    emit_pen(&mut self.pending_pen_up, phase, point, pressure, time, output);
                }
            } else {
                let phase = match slot.change {
                    Change::Lifted => Some(Phase::Up),
                    Change::Started => Some(Phase::Down),
                    Change::Moved if slot.active => Some(Phase::Move),
                    Change::Moved | Change::None => None,
                };
                if let Some(phase) = phase {
                    output.push(Input::Touch { id: slot.id, phase, point, time });
                }
            }
            if slot.change == Change::Lifted {
                slot.active = false;
            }
            slot.change = Change::None;
        }
    }
}

fn emit_pen(
    pending: &mut Option<(Point, Seconds)>,
    phase: Phase,
    point: Point,
    pressure: f32,
    time: Seconds,
    output: &mut Vec<Input>,
) {
    match phase {
        Phase::Up => *pending = Some((point, time)),
        Phase::Down => {
            let rejoin = pending.take().filter(|(last, at)| {
                time - at <= PEN_REJOIN_TIME
                    && last.distance_squared(point) <= PEN_REJOIN_DISTANCE * PEN_REJOIN_DISTANCE
            });
            if let Some((last, at)) = pending.take() {
                output.push(Input::Pen { phase: Phase::Up, point: last, pressure: 0.0, time: at });
            }
            let joined = if rejoin.is_some() { Phase::Move } else { Phase::Down };
            output.push(Input::Pen { phase: joined, point, pressure, time });
        }
        Phase::Move => output.push(Input::Pen { phase, point, pressure, time }),
    }
}

/// uevent 的內容是以 0 分隔的「動作@路徑」與 `鍵=值`；電源（`SUBSYSTEM=power_supply`）的才算
#[must_use]
pub fn is_power_event(message: &[u8]) -> bool {
    message.split(|byte| *byte == 0).any(|part| part == b"SUBSYSTEM=power_supply")
}

/// USB 電源的 `online`：0 是沒接；Sage 接電腦時是 2（2026-12-09 記錄檔），不能只認 1
#[must_use]
pub fn usb_online(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty() && value != "0"
}

/// 兩顆翻頁鍵要不要對調：`rotation` 是驅動的旋轉值。直式時兩顆鍵在右側、上面那顆（193）往前翻；
/// 轉向後用觸控同一套座標轉換算出兩顆鍵在畫面上的位置，左邊或上面那顆往前翻、右邊或下面那顆往後翻。
/// 兩顆鍵沿著面板的 X 軸排（面板 X 對到直式的高，見 `docs/hardware.md`）
#[must_use]
pub const fn buttons_flipped(rotation: u8) -> bool {
    let transform = Transform { rotation, width: 100, height: 100, scale: (1.0, 1.0) };
    let (upper, lower) = (transform.apply(30, 0), transform.apply(70, 0));
    (lower.x - upper.x) + (lower.y - upper.y) < 0
}

/// 按鍵事件；`landscape_flip` 時兩顆翻頁鍵對調（見 `buttons_flipped`）
#[must_use]
pub const fn key(event: RawEvent, landscape_flip: bool) -> Option<Input> {
    if event.kind != EV_KEY || event.value == 2 {
        return None;
    }
    let button = match (event.code, landscape_flip) {
        (193, false) | (194, true) => Button::Backward,
        (194, false) | (193, true) => Button::Forward,
        (116, _) => Button::Power,
        (59 | 35, _) => Button::Cover,
        (331, _) => Button::Eraser,
        _ => return None,
    };
    Some(Input::Button { button, pressed: event.value == 1, time: event.time })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PORTRAIT: Transform = Transform { rotation: 1, width: 1440, height: 1920, scale: (1.0, 1.0) };

    fn event(kind: u16, code: u16, value: i32, time: Seconds) -> RawEvent {
        RawEvent { time, kind, code, value }
    }

    fn contact(touches: &mut Touches, id: i32, (x, y): (i32, i32), tool: i32, time: Seconds) -> Vec<Input> {
        let mut output = Vec::new();
        for raw in [
            event(EV_ABS, ABS_MT_SLOT, 0, time),
            event(EV_ABS, ABS_MT_TRACKING_ID, id, time),
            event(EV_ABS, ABS_MT_TOOL_TYPE, tool, time),
            event(EV_ABS, ABS_MT_POSITION_X, x, time),
            event(EV_ABS, ABS_MT_POSITION_Y, y, time),
            event(EV_SYN, SYN_REPORT, 0, time),
        ] {
            touches.feed(raw, PORTRAIT, &mut output);
        }
        output
    }

    fn lift(touches: &mut Touches, time: Seconds) -> Vec<Input> {
        let mut output = Vec::new();
        touches.feed(event(EV_ABS, ABS_MT_TRACKING_ID, -1, time), PORTRAIT, &mut output);
        touches.feed(event(EV_SYN, SYN_REPORT, 0, time), PORTRAIT, &mut output);
        output
    }

    #[test]
    fn raw_bytes_decode_little_endian() {
        let mut bytes = [0; EVENT_SIZE];
        bytes[..4].copy_from_slice(&5_i32.to_le_bytes());
        bytes[4..8].copy_from_slice(&250_000_i32.to_le_bytes());
        bytes[8..10].copy_from_slice(&EV_KEY.to_le_bytes());
        bytes[10..12].copy_from_slice(&194_u16.to_le_bytes());
        bytes[12..].copy_from_slice(&1_i32.to_le_bytes());
        assert_eq!(parse(&bytes), RawEvent { time: 5.25, kind: EV_KEY, code: 194, value: 1 });
    }

    #[test]
    fn portrait_swaps_axes_and_mirrors_x() {
        assert_eq!(PORTRAIT.apply(100, 200), Point::new(1440 - 1 - 200, 100));
        let upside_down = Transform { rotation: 3, ..PORTRAIT };
        assert_eq!(upside_down.apply(100, 200), Point::new(200, 1920 - 1 - 100));
    }

    #[test]
    fn panel_ranges_are_scaled_to_pixels() {
        // 面板 X 0～3839 對到直式的 1920 高、Y 0～2879 對到 1440 寬
        let scaled = Transform { scale: (scale(3839, 1920), scale(2879, 1440)), ..PORTRAIT };
        assert_eq!(scaled.apply(3839, 0), Point::new(1439, 1919));
        assert_eq!(scaled.apply(0, 2879), Point::new(0, 0));
        assert_eq!(scale(0, 1920), 1.0, "讀不到範圍時不縮放");
    }

    #[test]
    fn a_finger_goes_down_moves_and_lifts() {
        let mut touches = Touches::default();
        let down = contact(&mut touches, 7, (300, 400), 0, 1.0);
        assert!(matches!(down[..], [Input::Touch { id: 7, phase: Phase::Down, .. }]), "{down:?}");
        let mut moved = Vec::new();
        touches.feed(event(EV_ABS, ABS_MT_POSITION_X, 320, 1.1), PORTRAIT, &mut moved);
        touches.feed(event(EV_SYN, SYN_REPORT, 0, 1.1), PORTRAIT, &mut moved);
        assert!(
            matches!(moved[..], [Input::Touch { phase: Phase::Move, point, .. }] if point == PORTRAIT.apply(320, 400))
        );
        assert!(matches!(lift(&mut touches, 1.2)[..], [Input::Touch { phase: Phase::Up, .. }]));
    }

    #[test]
    fn a_pen_that_drops_out_briefly_continues_the_same_stroke() {
        let mut touches = Touches::default();
        contact(&mut touches, 1, (500, 500), TOOL_PEN, 2.0);
        assert_eq!(lift(&mut touches, 2.01), [], "先不送抬起");
        let again = contact(&mut touches, 2, (505, 503), TOOL_PEN, 2.05);
        assert!(matches!(again[..], [Input::Pen { phase: Phase::Move, .. }]), "接回同一筆：{again:?}");
        lift(&mut touches, 2.1);
        let mut flushed = Vec::new();
        touches.flush(2.5, &mut flushed);
        assert!(matches!(flushed[..], [Input::Pen { phase: Phase::Up, .. }]), "{flushed:?}");
        let far = contact(&mut touches, 3, (900, 900), TOOL_PEN, 2.6);
        assert!(matches!(far[..], [Input::Pen { phase: Phase::Down, .. }]));
    }

    fn pen_frame(touches: &mut Touches, (x, y): (i32, i32), pressure: i32, time: Seconds) -> Vec<Input> {
        let mut output = Vec::new();
        for raw in [
            event(EV_ABS, ABS_MT_POSITION_X, x, time),
            event(EV_ABS, ABS_MT_POSITION_Y, y, time),
            event(EV_ABS, ABS_MT_PRESSURE, pressure, time),
            event(EV_SYN, SYN_REPORT, 0, time),
        ] {
            touches.feed(raw, PORTRAIT, &mut output);
        }
        output
    }

    #[test]
    fn a_hovering_pen_does_not_ink_until_it_presses() {
        let mut touches = Touches::default();
        let mut output = Vec::new();
        for raw in [
            event(EV_ABS, ABS_MT_SLOT, 0, 3.0),
            event(EV_ABS, ABS_MT_TRACKING_ID, 9, 3.0),
            event(EV_ABS, ABS_MT_TOOL_TYPE, TOOL_PEN, 3.0),
        ] {
            touches.feed(raw, PORTRAIT, &mut output);
        }
        assert_eq!(pen_frame(&mut touches, (500, 500), 0, 3.0), [], "懸停");
        assert_eq!(pen_frame(&mut touches, (520, 500), 0, 3.01), [], "懸停中移動");
        let down = pen_frame(&mut touches, (540, 500), 900, 3.02);
        assert!(matches!(down[..], [Input::Pen { phase: Phase::Down, .. }]), "{down:?}");
        let moved = pen_frame(&mut touches, (560, 500), 800, 3.03);
        assert!(matches!(moved[..], [Input::Pen { phase: Phase::Move, .. }]), "{moved:?}");
        assert_eq!(pen_frame(&mut touches, (580, 500), 0, 3.04), [], "提起來懸停：先等看看會不會接回");
        let mut flushed = Vec::new();
        touches.flush(3.5, &mut flushed);
        assert!(matches!(flushed[..], [Input::Pen { phase: Phase::Up, .. }]), "{flushed:?}");
        assert_eq!(pen_frame(&mut touches, (900, 900), 0, 3.6), [], "又懸停，不畫");
    }

    #[test]
    fn any_nonzero_usb_online_value_means_plugged_in() {
        assert!(usb_online("1"));
        assert!(usb_online("2\n"), "Sage 接 Mac");
        assert!(!usb_online("0"));
        assert!(!usb_online(""), "讀不到");
    }

    #[test]
    fn page_buttons_follow_the_rotation() {
        // 驅動的旋轉值：直式 1、倒過來 3、兩個橫式 0 與 2
        assert!(!buttons_flipped(1), "直式：上面那顆往前翻");
        assert!(buttons_flipped(3), "倒過來：原本上面那顆跑到下面");
        assert!(buttons_flipped(0));
        assert!(!buttons_flipped(2));
    }

    #[test]
    fn keys_map_to_buttons_and_repeats_are_ignored() {
        let press = |code, value| key(event(EV_KEY, code, value, 0.0), false);
        assert!(matches!(press(194, 1), Some(Input::Button { button: Button::Forward, pressed: true, .. })));
        assert!(matches!(press(116, 0), Some(Input::Button { button: Button::Power, pressed: false, .. })));
        assert_eq!(press(194, 2), None);
        assert!(matches!(key(event(EV_KEY, 194, 1, 0.0), true), Some(Input::Button { button: Button::Backward, .. })));
    }

    #[test]
    fn only_power_supply_uevents_count() {
        let power = b"change@/devices/platform/charger/power_supply/usb\0ACTION=change\0SUBSYSTEM=power_supply\0POWER_SUPPLY_ONLINE=2\0";
        assert!(is_power_event(power));
        let other = b"add@/devices/virtual/block/loop0\0ACTION=add\0SUBSYSTEM=block\0";
        assert!(!is_power_event(other));
    }
}
