//! 前光對話框：亮度、色溫（點滑桿或按加減），與開關。改了立刻生效，關閉時才存設定。

use crate::app::{Action, Command, Context, Refresh, Screen};
use crate::base::geometry::Rect;
use crate::base::numeric::{byte, f32_from_i32, quotient, round};
use crate::data::settings::Light;
use crate::input::Button;
use crate::input::gesture::Gesture;
use crate::render::graphics::Canvas;
use crate::render::icons::Icon;
use crate::ui::theme::{BAR_HEIGHT, BLACK, BODY_SIZE, GRAY, ICON_SIZE, LIGHT_GRAY, PADDING, THICK, THIN, WHITE};
use crate::ui::widgets::hits::Hits;
use crate::ui::widgets::panel::panel;
use crate::ui::widgets::text::{Align, icon, label};

const WIDTH: i32 = 1100;
const BRIGHTNESS_MAX: u8 = 100;
const WARMTH_MAX: u8 = 10;
/// 加減鍵每次調整的亮度
const BRIGHTNESS_STEP: u8 = 5;
const TRACK_HEIGHT: i32 = 16;
const KNOB_WIDTH: i32 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Control {
    Brightness,
    Warmth,
}

impl Control {
    const fn maximum(self) -> u8 {
        match self {
            Self::Brightness => BRIGHTNESS_MAX,
            Self::Warmth => WARMTH_MAX,
        }
    }

    const fn step(self) -> u8 {
        match self {
            Self::Brightness => BRIGHTNESS_STEP,
            Self::Warmth => 1,
        }
    }

    const fn value(self, light: Light) -> u8 {
        match self {
            Self::Brightness => light.brightness,
            Self::Warmth => light.warmth,
        }
    }

    const fn with(self, light: Light, value: u8) -> Light {
        match self {
            Self::Brightness => Light { brightness: value, on: true, ..light },
            Self::Warmth => Light { warmth: value, on: true, ..light },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Close,
    Toggle,
    Minus(Control),
    Plus(Control),
    Track(Control),
}

#[derive(Debug, Default)]
pub struct LightDialog {
    hits: Hits<Target>,
    frame: Rect,
}

impl LightDialog {
    fn control(&mut self, canvas: &mut Canvas, context: &Context, area: Rect, control: Control) {
        let light = context.settings.light;
        let value = control.value(light);
        let (heading, slider) = area.split_top(BAR_HEIGHT);
        let name = match control {
            Control::Brightness => "亮度",
            Control::Warmth => "色溫",
        };
        let shown = match control {
            Control::Brightness => format!("{value}%"),
            Control::Warmth => format!("{value}／{WARMTH_MAX}"),
        };
        label(canvas, &context.font, name, heading, (BODY_SIZE, BLACK, Align::Left));
        label(canvas, &context.font, &shown, heading, (BODY_SIZE, GRAY, Align::Right));
        let (minus, rest) = slider.split_left(BAR_HEIGHT);
        let (track_area, plus) = rest.split_right(BAR_HEIGHT);
        let shade = if light.on { BLACK } else { GRAY };
        icon(canvas, &context.icons, Icon::Minus, minus, ICON_SIZE, shade);
        icon(canvas, &context.icons, Icon::Plus, plus, ICON_SIZE, shade);
        let track_area = track_area.inset_horizontal(quotient(PADDING, 2));
        let middle = track_area.center().y;
        let track = Rect::new(
            track_area.left,
            middle - quotient(TRACK_HEIGHT, 2),
            track_area.right,
            middle + quotient(TRACK_HEIGHT, 2),
        );
        canvas.fill_rect(track, LIGHT_GRAY);
        let fraction = f32::from(value) / f32::from(control.maximum());
        let filled = track.left + round(f32_from_i32(track.width()) * fraction);
        canvas.fill_rect(Rect::new(track.left, track.top, filled, track.bottom), shade);
        let knob = Rect::new(
            filled - quotient(KNOB_WIDTH, 2),
            middle - quotient(BAR_HEIGHT, 4),
            filled + quotient(KNOB_WIDTH, 2),
            middle + quotient(BAR_HEIGHT, 4),
        );
        canvas.fill_rect(knob, shade);
        canvas.fill_rect(knob.inset(THIN * 2), WHITE);
        self.hits.push(minus, Target::Minus(control));
        self.hits.push(plus, Target::Plus(control));
        self.hits.push(track_area, Target::Track(control));
    }

    fn apply(target: Target, rect: Rect, point_x: i32, light: Light) -> Option<Light> {
        match target {
            Target::Close => None,
            Target::Toggle => Some(Light { on: !light.on, ..light }),
            Target::Minus(control) => Some(control.with(light, control.value(light).saturating_sub(control.step()))),
            Target::Plus(control) => {
                Some(control.with(light, control.value(light).saturating_add(control.step()).min(control.maximum())))
            }
            Target::Track(control) => {
                let inner = rect.inset_horizontal(quotient(PADDING, 2));
                let fraction =
                    (f32_from_i32(point_x - inner.left) / f32_from_i32(inner.width().max(1))).clamp(0.0, 1.0);
                Some(control.with(light, byte((fraction * f32::from(control.maximum())).round())))
            }
        }
    }
}

impl Screen for LightDialog {
    fn draw(&mut self, canvas: &mut Canvas, context: &Context) {
        self.hits.clear();
        let screen = canvas.rect();
        let width = WIDTH.min(screen.width() - PADDING * 2);
        let height = BAR_HEIGHT * 6 + THICK;
        let center = screen.center();
        self.frame = Rect::sized(center.x - quotient(width, 2), center.y - quotient(height, 2), width, height);
        panel(canvas, self.frame);
        let inner = self.frame.inset_horizontal(PADDING);
        let (header, rest) = inner.split_top(BAR_HEIGHT);
        label(canvas, &context.font, "前光", header, (BODY_SIZE, BLACK, Align::Left));
        let (_, close) = header.split_right(BAR_HEIGHT);
        icon(canvas, &context.icons, Icon::Close, close, ICON_SIZE, BLACK);
        self.hits.push(close, Target::Close);
        canvas.fill_rect(rest.split_top(THIN).0, LIGHT_GRAY);
        let (brightness, rest) = rest.split_top(BAR_HEIGHT * 2);
        self.control(canvas, context, brightness, Control::Brightness);
        let (warmth, rest) = rest.split_top(BAR_HEIGHT * 2);
        self.control(canvas, context, warmth, Control::Warmth);
        let toggle = rest.split_top(BAR_HEIGHT).0.inset(quotient(PADDING, 3));
        let toggle =
            Rect::sized(toggle.center().x - quotient(width, 4), toggle.top, quotient(width, 2), toggle.height());
        panel(canvas, toggle.inset(THICK));
        let text = if context.settings.light.on { "關閉前光" } else { "打開前光" };
        label(canvas, &context.font, text, toggle, (BODY_SIZE, BLACK, Align::Center));
        self.hits.push(toggle, Target::Toggle);
    }

    fn handle(&mut self, gesture: Gesture, context: &mut Context, _canvas: &mut Canvas) -> Vec<Command> {
        let close = vec![Command::Pop, Command::Act(Action::SaveSettings)];
        match gesture {
            Gesture::Tap(point) | Gesture::Hold(point) => {
                if !self.frame.contains(point) {
                    return close;
                }
                let Some((rect, target)) = self.hits.find(point) else { return Vec::new() };
                Self::apply(target, rect, point.x, context.settings.light)
                    .map_or(close, |light| vec![Command::Act(Action::Light(light)), Command::Redraw(Refresh::Fast)])
            }
            Gesture::Button { button: Button::Backward, pressed: false } => close,
            Gesture::Swipe { .. }
            | Gesture::Pen { .. }
            | Gesture::Button { .. }
            | Gesture::Orientation(_)
            | Gesture::Press(_) => Vec::new(),
        }
    }

    fn is_overlay(&self) -> bool {
        true
    }
}
