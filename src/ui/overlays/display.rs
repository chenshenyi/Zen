//! 顯示調整：文字方向、字級、行高、段距、留白、文字灰階（會重排的書才有）與翻幾頁全畫面重刷。
//! 只有兩個值的（文字方向、文字灰階）是左右兩格的切換，點哪格選哪個；其他按加減在固定的幾個值之間換。
//! 放在畫面下方，改了立刻重畫底下的頁面，關閉時才存設定。

use crate::app::{Action, Command, Context, Refresh, Screen};
use crate::base::geometry::Rect;
use crate::base::numeric::{quotient, round, signed};
use crate::data::settings::{FONT_SIZES, LINE_HEIGHTS, MARGINS, PARAGRAPH_SPACINGS, REFRESH_EVERY, Settings};
use crate::input::Button;
use crate::input::gesture::Gesture;
use crate::render::graphics::Canvas;
use crate::render::icons::Icon;
use crate::ui::theme::{BAR_HEIGHT, BLACK, BODY_SIZE, GRAY, ICON_SIZE, LIGHT_GRAY, PADDING, THICK, THIN, WHITE};

/// 切換鈕的高度
const BUTTON_HEIGHT: i32 = 84;
use crate::ui::widgets::hits::Hits;
use crate::ui::widgets::panel::panel;
use crate::ui::widgets::text::{Align, icon, label};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Direction,
    FontSize,
    LineHeight,
    ParagraphSpacing,
    Margin,
    Gray,
    Refresh,
}

/// `values` 裡最接近 `current` 的位置
fn nearest(values: impl Iterator<Item = f32>, current: f32) -> usize {
    values
        .enumerate()
        .min_by(|(_, a), (_, b)| (a - current).abs().total_cmp(&(b - current).abs()))
        .map_or(0, |(position, _)| position)
}

/// 0.25 → "0.25"、1.0 → "1"、0.5 → "0.5"
fn trim_number(value: f32) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl Row {
    const fn name(self) -> &'static str {
        match self {
            Self::Direction => "文字方向",
            Self::FontSize => "字級",
            Self::LineHeight => "行高",
            Self::ParagraphSpacing => "段距",
            Self::Margin => "留白",
            Self::Gray => "文字灰階",
            Self::Refresh => "全畫面重刷",
        }
    }

    const fn count(self) -> usize {
        match self {
            Self::Direction | Self::Gray => 2,
            Self::FontSize => FONT_SIZES.len(),
            Self::LineHeight => LINE_HEIGHTS.len(),
            Self::ParagraphSpacing => PARAGRAPH_SPACINGS.len(),
            Self::Margin => MARGINS.len(),
            Self::Refresh => REFRESH_EVERY.len(),
        }
    }

    /// 目前的值在可選的值裡是第幾個（不在裡面時取最接近的）
    fn position(self, settings: &Settings) -> usize {
        match self {
            Self::Direction => usize::from(settings.vertical),
            Self::Gray => usize::from(settings.mono_text),
            Self::FontSize => nearest(FONT_SIZES.into_iter(), settings.font_size),
            Self::LineHeight => nearest(LINE_HEIGHTS.into_iter(), settings.line_height),
            Self::ParagraphSpacing => nearest(PARAGRAPH_SPACINGS.into_iter(), settings.paragraph_spacing),
            Self::Margin => MARGINS
                .iter()
                .enumerate()
                .min_by_key(|(_, margin)| (**margin - settings.margin).abs())
                .map_or(0, |(position, _)| position),
            Self::Refresh => REFRESH_EVERY.iter().position(|every| *every >= settings.full_refresh_every).unwrap_or(0),
        }
    }

    fn set(self, settings: &mut Settings, position: usize) {
        match self {
            Self::Direction => settings.vertical = position > 0,
            Self::Gray => settings.mono_text = position > 0,
            Self::FontSize => settings.font_size = FONT_SIZES.get(position).copied().unwrap_or(settings.font_size),
            Self::LineHeight => {
                settings.line_height = LINE_HEIGHTS.get(position).copied().unwrap_or(settings.line_height);
            }
            Self::ParagraphSpacing => {
                settings.paragraph_spacing =
                    PARAGRAPH_SPACINGS.get(position).copied().unwrap_or(settings.paragraph_spacing);
            }
            Self::Margin => settings.margin = MARGINS.get(position).copied().unwrap_or(settings.margin),
            Self::Refresh => {
                settings.full_refresh_every =
                    REFRESH_EVERY.get(position).copied().unwrap_or(settings.full_refresh_every);
            }
        }
    }

    /// 只有兩個值、畫成切換的列：兩格的名稱
    const fn choices(self) -> Option<[&'static str; 2]> {
        match self {
            Self::Direction => Some(["橫排", "直排"]),
            Self::Gray => Some(["16 階", "黑白"]),
            Self::FontSize | Self::LineHeight | Self::ParagraphSpacing | Self::Margin | Self::Refresh => None,
        }
    }

    fn shown(self, settings: &Settings) -> String {
        match self {
            Self::Direction => if settings.vertical { "直排" } else { "橫排" }.to_owned(),
            Self::Gray => if settings.mono_text { "黑白" } else { "16 階" }.to_owned(),
            Self::FontSize => round(settings.font_size).to_string(),
            Self::LineHeight => format!("{:.1}", settings.line_height),
            Self::ParagraphSpacing if settings.paragraph_spacing <= 0.0 => "無".to_owned(),
            Self::ParagraphSpacing => format!("{} 字", trim_number(settings.paragraph_spacing)),
            Self::Margin => settings.margin.to_string(),
            Self::Refresh if settings.full_refresh_every == 0 => "不重刷".to_owned(),
            Self::Refresh => format!("每 {} 頁", settings.full_refresh_every),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Close,
    Minus(Row),
    Plus(Row),
    /// 切換的第幾格
    Choose(Row, usize),
}

#[derive(Debug)]
pub struct DisplayDialog {
    rows: Vec<Row>,
    hits: Hits<Target>,
    frame: Rect,
}

impl DisplayDialog {
    /// `reflows`：書會依字級重排（EPUB）；PDF 只有重刷頻率可調
    #[must_use]
    pub fn new(reflows: bool) -> Self {
        let rows = if reflows {
            vec![
                Row::Direction,
                Row::FontSize,
                Row::LineHeight,
                Row::ParagraphSpacing,
                Row::Margin,
                Row::Gray,
                Row::Refresh,
            ]
        } else {
            vec![Row::Refresh]
        };
        Self { rows, hits: Hits::default(), frame: Rect::default() }
    }

    /// 畫兩格的切換（佔列右邊加減與數值的位置）：外框，選中的那格塗黑、字反白
    fn toggle(&mut self, canvas: &mut Canvas, context: &Context, row: Row, choices: [&str; 2], line: Rect) {
        let control = line.split_right(BAR_HEIGHT * 3).1.inset(quotient(BAR_HEIGHT - BUTTON_HEIGHT, 2));
        canvas.fill_rect(control, BLACK);
        canvas.fill_rect(control.inset(THICK), WHITE);
        let selected = row.position(&context.settings);
        let halves = control.split_left(quotient(control.width(), 2));
        for (choice, (half, name)) in <[Rect; 2]>::from(halves).into_iter().zip(choices).enumerate() {
            let chosen = choice == selected;
            if chosen {
                canvas.fill_rect(half, BLACK);
            }
            let ink = if chosen { WHITE } else { BLACK };
            label(canvas, &context.font, name, half, (BODY_SIZE, ink, Align::Center));
            self.hits.push(half, Target::Choose(row, choice));
        }
    }

    /// 按了加減：回傳有沒有改
    fn step(row: Row, forward: bool, settings: &mut Settings) -> bool {
        let position = row.position(settings);
        let next = if forward { (position + 1).min(row.count() - 1) } else { position.saturating_sub(1) };
        let before = settings.clone();
        row.set(settings, next);
        *settings != before
    }
}

impl Screen for DisplayDialog {
    fn draw(&mut self, canvas: &mut Canvas, context: &Context) {
        self.hits.clear();
        let screen = canvas.rect();
        let height = BAR_HEIGHT * (1 + signed(self.rows.len())) + THICK * 2;
        self.frame = Rect::new(screen.left, screen.bottom - height, screen.right, screen.bottom);
        panel(canvas, self.frame);
        let inner = self.frame.inset_horizontal(PADDING);
        let (header, mut rest) = inner.split_top(BAR_HEIGHT);
        label(canvas, &context.font, "顯示調整", header, (BODY_SIZE, BLACK, Align::Left));
        let close = header.split_right(BAR_HEIGHT).1;
        icon(canvas, &context.icons, Icon::Close, close, ICON_SIZE, BLACK);
        self.hits.push(close, Target::Close);
        for row in self.rows.clone() {
            let (line, after) = rest.split_top(BAR_HEIGHT);
            rest = after;
            canvas.fill_rect(line.split_top(THIN).0, LIGHT_GRAY);
            if let Some(choices) = row.choices() {
                label(canvas, &context.font, row.name(), line, (BODY_SIZE, BLACK, Align::Left));
                self.toggle(canvas, context, row, choices, line);
                continue;
            }
            let (text, plus) = line.split_right(BAR_HEIGHT);
            let (text, minus) = text.split_right(BAR_HEIGHT);
            let (name, value) = text.split_right(quotient(text.width(), 2));
            label(canvas, &context.font, row.name(), name, (BODY_SIZE, BLACK, Align::Left));
            label(canvas, &context.font, &row.shown(&context.settings), value.split_right(PADDING).0, {
                (BODY_SIZE, GRAY, Align::Right)
            });
            let position = row.position(&context.settings);
            let shade = |enabled: bool| if enabled { BLACK } else { LIGHT_GRAY };
            icon(canvas, &context.icons, Icon::Minus, minus, ICON_SIZE, shade(position > 0));
            icon(canvas, &context.icons, Icon::Plus, plus, ICON_SIZE, shade(position + 1 < row.count()));
            self.hits.push(minus, Target::Minus(row));
            self.hits.push(plus, Target::Plus(row));
        }
    }

    fn handle(&mut self, gesture: Gesture, context: &mut Context, _canvas: &mut Canvas) -> Vec<Command> {
        let close = vec![Command::Pop, Command::Act(Action::SaveSettings)];
        match gesture {
            Gesture::Tap(point) | Gesture::Hold(point) => {
                if !self.frame.contains(point) {
                    return close;
                }
                let changed = match self.hits.find(point).map(|(_, target)| target) {
                    None => false,
                    Some(Target::Close) => return close,
                    Some(Target::Minus(row)) => Self::step(row, false, &mut context.settings),
                    Some(Target::Plus(row)) => Self::step(row, true, &mut context.settings),
                    Some(Target::Choose(row, choice)) => {
                        let before = row.position(&context.settings);
                        row.set(&mut context.settings, choice);
                        before != choice
                    }
                };
                if changed { vec![Command::Redraw(Refresh::Partial)] } else { Vec::new() }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_move_between_the_fixed_values_and_stop_at_the_ends() {
        let mut settings = Settings { font_size: 45.0, ..Settings::default() };
        assert!(DisplayDialog::step(Row::FontSize, true, &mut settings), "45 最接近 44，下一個是 50");
        assert!((settings.font_size - 50.0).abs() < f32::EPSILON);
        settings.margin = MARGINS[0];
        assert!(!DisplayDialog::step(Row::Margin, false, &mut settings), "已經最小");
        settings.full_refresh_every = 8;
        assert!(DisplayDialog::step(Row::Refresh, false, &mut settings));
        assert_eq!(settings.full_refresh_every, 4);
        assert_eq!(Row::Refresh.shown(&Settings { full_refresh_every: 0, ..Settings::default() }), "不重刷");
    }

    #[test]
    fn direction_is_a_toggle_whose_halves_pick_a_side() {
        let mut settings = Settings::default();
        assert_eq!(Row::Direction.choices(), Some(["橫排", "直排"]));
        assert_eq!(Row::FontSize.choices(), None);
        Row::Direction.set(&mut settings, 1);
        assert!(settings.vertical);
        assert_eq!(Row::Direction.position(&settings), 1);
        Row::Direction.set(&mut settings, 0);
        assert!(!settings.vertical);
    }
}
