//! 下拉選單：從按鈕下方展開，點一項送出它的動作，點外面關閉。

use crate::app::{Action, Command, Context, Screen};
use crate::base::geometry::Rect;
use crate::base::numeric::{quotient, round, signed};
use crate::input::Button;
use crate::input::gesture::Gesture;
use crate::render::graphics::Canvas;
use crate::render::icons::Icon;
use crate::ui::theme::{BLACK, BODY_SIZE, ICON_SIZE, LIGHT_GRAY, MENU_ROW, PADDING, THICK, THIN};
use crate::ui::widgets::hits::Hits;
use crate::ui::widgets::panel::panel;
use crate::ui::widgets::text::{Align, icon, label};

/// 勾選記號的大小
const MARK: i32 = 18;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    pub label: String,
    pub icon: Option<Icon>,
    pub action: Action,
    pub checked: bool,
}

impl MenuItem {
    #[must_use]
    pub fn new(label: &str, icon: Option<Icon>, action: Action) -> Self {
        Self { label: label.to_owned(), icon, action, checked: false }
    }

    #[must_use]
    pub const fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }
}

#[derive(Debug)]
pub struct Menu {
    items: Vec<MenuItem>,
    anchor: Rect,
    frame: Rect,
    hits: Hits<usize>,
}

impl Menu {
    #[must_use]
    pub fn new(items: Vec<MenuItem>, anchor: Rect) -> Self {
        Self { items, anchor, frame: Rect::default(), hits: Hits::default() }
    }

    fn layout(&self, canvas: &Canvas, context: &Context) -> Rect {
        let has_icons = self.items.iter().any(|item| item.icon.is_some());
        let text = self.items.iter().map(|item| round(context.font.width(&item.label, BODY_SIZE))).max().unwrap_or(0);
        let width = text + PADDING * 3 + MARK + if has_icons { ICON_SIZE + PADDING } else { 0 };
        let height = MENU_ROW * signed(self.items.len());
        let screen = canvas.rect().inset(THICK * 2);
        let left = (self.anchor.right - width).clamp(screen.left, (screen.right - width).max(screen.left));
        let top =
            if self.anchor.bottom + height <= screen.bottom { self.anchor.bottom } else { self.anchor.top - height };
        Rect::sized(left, top.max(screen.top), width, height)
    }
}

impl Screen for Menu {
    fn draw(&mut self, canvas: &mut Canvas, context: &Context) {
        self.frame = self.layout(canvas, context);
        self.hits.clear();
        panel(canvas, self.frame);
        let has_icons = self.items.iter().any(|item| item.icon.is_some());
        let mut remaining = self.frame;
        for (position, item) in self.items.iter().enumerate() {
            let (row, after) = remaining.split_top(MENU_ROW);
            remaining = after;
            if position > 0 {
                canvas.fill_rect(row.split_top(THIN).0.inset_horizontal(PADDING), LIGHT_GRAY);
            }
            let mut inner = row.split_left(PADDING).1;
            if has_icons {
                let (cell, after_icon) = inner.split_left(ICON_SIZE + PADDING);
                if let Some(which) = item.icon {
                    icon(canvas, &context.icons, which, cell.split_right(PADDING).0, ICON_SIZE, BLACK);
                }
                inner = after_icon;
            }
            let (text, mark) = inner.split_right(MARK + PADDING * 2);
            label(canvas, &context.font, &item.label, text, (BODY_SIZE, BLACK, Align::Left));
            if item.checked {
                let center = mark.center();
                canvas.fill_rect(
                    Rect::sized(center.x - quotient(MARK, 2), center.y - quotient(MARK, 2), MARK, MARK),
                    BLACK,
                );
            }
            self.hits.push(row, position);
        }
    }

    fn handle(&mut self, gesture: Gesture, _context: &mut Context, _canvas: &mut Canvas) -> Vec<Command> {
        match gesture {
            Gesture::Tap(point) | Gesture::Hold(point) => {
                let chosen = self.frame.contains(point).then(|| self.hits.find(point)).flatten();
                chosen
                    .and_then(|(_, position)| self.items.get(position))
                    .map_or_else(|| vec![Command::Pop], |item| vec![Command::Pop, Command::Act(item.action.clone())])
            }
            Gesture::Button { button: Button::Backward, pressed: false } => vec![Command::Pop],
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
