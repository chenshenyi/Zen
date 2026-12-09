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
    assert!(matches!(moved[..], [Input::Touch { phase: Phase::Move, point, .. }] if point == PORTRAIT.apply(320, 400)));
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
