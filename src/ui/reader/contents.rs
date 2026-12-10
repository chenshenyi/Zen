//! 清單畫面：閱讀的目錄（依層級縮排，目前讀到的那一項左邊有黑條，點一項跳過去），
//! 也用在書籤清單、跳轉標記清單與選項（點一項送出對應的動作）。上方列不畫時間與電量，右邊可以放按鈕：
//! 目錄、書籤、跳轉標記三個清單放同樣三個鍵（`Reader::list_buttons`），目前這個反白。

use super::document::Entry;
use crate::app::{Action, Command, Context, Refresh, Screen};
use crate::base::geometry::Rect;
use crate::base::numeric::{index, quotient, quotient_usize, signed};
use crate::input::Button;
use crate::input::gesture::{Direction, Gesture};
use crate::render::graphics::Canvas;
use crate::render::icons::Icon;
use crate::ui::theme::{BAR_HEIGHT, BLACK, BODY_SIZE, LIGHT_GRAY, MENU_ROW, PADDING, THIN};
use crate::ui::widgets::bar::{pager, plain_bar};
use crate::ui::widgets::hits::Hits;
use crate::ui::widgets::text::{Align, label};

/// 目前這項的標記寬度
const MARKER: i32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Back,
    Entry(usize),
    /// 上方列右邊第幾個按鈕
    Button(usize),
    Previous,
    Next,
}

#[derive(Debug)]
pub struct Contents {
    title: String,
    entries: Vec<Entry>,
    /// 點第幾項送出的動作；空的時候送 `GoToEntry(第幾項)`
    actions: Vec<Action>,
    current: Option<usize>,
    page: Option<usize>,
    pages: usize,
    hits: Hits<Target>,
    /// 上方列右邊的按鈕：點了關掉清單、送出動作；`selected` 是目前這個清單自己的鍵（反白、不能點）
    buttons: Vec<(Icon, Action)>,
    selected: Option<usize>,
    /// 沒有項目時的說明
    empty: &'static str,
}

impl Contents {
    #[must_use]
    pub fn new(entries: Vec<Entry>, current: Option<usize>) -> Self {
        Self {
            title: "目錄".to_owned(),
            entries,
            actions: Vec::new(),
            current,
            page: None,
            pages: 1,
            hits: Hits::default(),
            buttons: Vec::new(),
            selected: None,
            empty: "這本書沒有目錄",
        }
    }

    /// 上方列右邊加按鈕；`selected` 是代表這個清單自己的那一個
    #[must_use]
    pub fn with_buttons(mut self, (buttons, selected): (Vec<(Icon, Action)>, Option<usize>)) -> Self {
        self.buttons = buttons;
        self.selected = selected;
        self
    }

    /// 沒有項目時顯示的說明
    #[must_use]
    pub const fn with_empty(mut self, empty: &'static str) -> Self {
        self.empty = empty;
        self
    }

    /// 選項清單：每項的文字與點了送出的動作；`current` 那一項標出來
    #[must_use]
    pub fn choices(title: &str, choices: Vec<(String, Action)>, current: Option<usize>) -> Self {
        let (entries, actions) =
            choices.into_iter().map(|(text, action)| (Entry { title: text, depth: 0 }, action)).unzip();
        Self {
            title: title.to_owned(),
            entries,
            actions,
            current,
            page: None,
            pages: 1,
            hits: Hits::default(),
            buttons: Vec::new(),
            selected: None,
            empty: "沒有選項",
        }
    }

    fn turn(&mut self, forward: bool) -> Vec<Command> {
        let page = self.page.unwrap_or(0);
        let next = if forward { (page + 1).min(self.pages.saturating_sub(1)) } else { page.saturating_sub(1) };
        if next == page {
            return Vec::new();
        }
        self.page = Some(next);
        vec![Command::Redraw(Refresh::Partial)]
    }
}

impl Screen for Contents {
    fn draw(&mut self, canvas: &mut Canvas, context: &Context) {
        self.hits.clear();
        let (bar, below) = canvas.rect().split_top(BAR_HEIGHT);
        let (list, bottom) = below.split_bottom(BAR_HEIGHT);
        let buttons: Vec<(Icon, Target)> =
            self.buttons.iter().enumerate().map(|(position, (icon, _))| (*icon, Target::Button(position))).collect();
        let heading = (Some(Target::Back), self.title.as_str());
        plain_bar(canvas, context, bar, heading, (&buttons, self.selected), &mut self.hits);
        let per_page = index(quotient(list.height(), MENU_ROW)).max(1);
        self.pages = quotient_usize(self.entries.len() + per_page - 1, per_page).max(1);
        let page = self.page.unwrap_or_else(|| quotient_usize(self.current.unwrap_or(0), per_page)).min(self.pages - 1);
        self.page = Some(page);
        let mut remaining = list;
        for (position, entry) in self.entries.iter().enumerate().skip(page * per_page).take(per_page) {
            let (row, after) = remaining.split_top(MENU_ROW);
            remaining = after;
            if self.current == Some(position) {
                canvas.fill_rect(
                    Rect::new(row.left, row.top + THIN * 4, row.left + MARKER, row.bottom - THIN * 4),
                    BLACK,
                );
            }
            let indent = PADDING * (1 + signed(entry.depth.min(4)));
            let text = Rect::new(row.left + indent, row.top, row.right - PADDING, row.bottom);
            label(canvas, &context.font, &entry.title, text, (BODY_SIZE, BLACK, Align::Left));
            canvas.fill_rect(row.split_bottom(THIN).1.inset_horizontal(PADDING), LIGHT_GRAY);
            self.hits.push(row, Target::Entry(position));
        }
        if self.entries.is_empty() {
            label(
                canvas,
                &context.font,
                self.empty,
                list.split_top(BAR_HEIGHT * 2).0,
                (BODY_SIZE, BLACK, Align::Center),
            );
        }
        let info = format!("{} 項", self.entries.len());
        pager(canvas, context, bottom, (&info, page, self.pages), (Target::Previous, Target::Next), &mut self.hits);
    }

    fn handle(&mut self, gesture: Gesture, _context: &mut Context, _canvas: &mut Canvas) -> Vec<Command> {
        match gesture {
            Gesture::Tap(point) => match self.hits.find(point).map(|(_, target)| target) {
                Some(Target::Back) => vec![Command::Pop],
                Some(Target::Entry(position)) => {
                    let action = self.actions.get(position).cloned().unwrap_or(Action::GoToEntry(position));
                    vec![Command::Pop, Command::Act(action)]
                }
                Some(Target::Button(position)) => match self.buttons.get(position) {
                    Some((_, action)) => vec![Command::Pop, Command::Act(action.clone())],
                    None => Vec::new(),
                },
                Some(Target::Previous) => self.turn(false),
                Some(Target::Next) => self.turn(true),
                None => Vec::new(),
            },
            Gesture::Swipe { direction: Direction::Left, .. }
            | Gesture::Button { button: Button::Forward, pressed: false } => self.turn(true),
            Gesture::Swipe { direction: Direction::Right, .. }
            | Gesture::Button { button: Button::Backward, pressed: false } => self.turn(false),
            Gesture::Hold(_)
            | Gesture::Swipe { .. }
            | Gesture::Pen { .. }
            | Gesture::Button { .. }
            | Gesture::Orientation(_)
            | Gesture::Press(_) => Vec::new(),
        }
    }
}
