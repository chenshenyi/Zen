//! 篩選畫面：第一層列出欄位（右邊是勾了哪些值），點欄位進第二層勾選它出現過的值，可以勾很多個。
//! 有書沒有值的欄位，選項最前面是「（未設定）」。同一個欄位勾的值符合任一個就算，不同欄位都要符合（`Filter`）。返回第一層時才套用到書庫。

use crate::app::{Action, Command, Context, Refresh, Screen};
use crate::base::geometry::Rect;
use crate::base::numeric::{index, quotient, quotient_usize};
use crate::data::library::order;
use crate::data::settings::{Filter, shown};
use crate::input::Button;
use crate::input::gesture::{Direction, Gesture};
use crate::render::graphics::Canvas;
use crate::ui::theme::{BAR_HEIGHT, BLACK, BODY_SIZE, GRAY, LIGHT_GRAY, MENU_ROW, PADDING, SMALL_SIZE, THIN, WHITE};
use crate::ui::widgets::bar::{pager, top_bar};
use crate::ui::widgets::hits::Hits;
use crate::ui::widgets::text::{Align, label};

/// 勾選框的邊長與框線粗細
const BOX: i32 = 36;
const BOX_BORDER: i32 = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    Back,
    Row(usize),
    Previous,
    Next,
}

/// 一列：文字、右邊的說明（第一層）或勾選框（第二層）
#[derive(Debug, Clone, PartialEq, Eq)]
enum Row {
    /// 清掉全部條件（第一層）或這個欄位的條件（第二層）
    Clear(String),
    Field(String, String),
    Value {
        value: String,
        count: usize,
        checked: bool,
    },
}

#[derive(Debug)]
pub struct FilterPicker {
    draft: Filter,
    /// 正在勾選的欄位；`None` 是第一層
    field: Option<String>,
    page: usize,
    pages: usize,
    hits: Hits<Target>,
}

impl FilterPicker {
    #[must_use]
    pub fn new(current: Filter) -> Self {
        Self { draft: current, field: None, page: 0, pages: 1, hits: Hits::default() }
    }

    fn rows(&self, context: &Context) -> Vec<Row> {
        self.field.as_ref().map_or_else(
            || {
                let clear = if self.draft.is_active() { "清除全部條件" } else { "不篩選" };
                let fields = context.library.fields.iter().filter(|field| field.filter);
                let mut rows = vec![Row::Clear(clear.to_owned())];
                rows.extend(fields.map(|field| Row::Field(field.name.clone(), self.draft.shown_values(&field.name))));
                rows
            },
            |field| {
                let mut rows = vec![Row::Clear("全部（不限）".to_owned())];
                rows.extend(order::values_of(&context.library, field).into_iter().map(|(value, count)| {
                    let checked = self.draft.has(field, &value);
                    Row::Value { value, count, checked }
                }));
                rows
            },
        )
    }

    fn back(&mut self) -> Vec<Command> {
        if self.field.take().is_some() {
            self.page = 0;
            return vec![Command::Redraw(Refresh::Partial)];
        }
        vec![Command::Pop, Command::Act(Action::Filter(self.draft.clone()))]
    }

    fn pick(&mut self, row: Row) -> Vec<Command> {
        match (row, self.field.clone()) {
            (Row::Clear(_), None) => self.draft = Filter::default(),
            (Row::Clear(_), Some(field)) => self.draft.clear_field(&field),
            (Row::Field(name, _), _) => {
                self.field = Some(name);
                self.page = 0;
            }
            (Row::Value { value, .. }, Some(field)) => self.draft.toggle(&field, &value),
            (Row::Value { .. }, None) => return Vec::new(),
        }
        vec![Command::Redraw(Refresh::Partial)]
    }

    fn turn(&mut self, forward: bool) -> Vec<Command> {
        let page =
            if forward { (self.page + 1).min(self.pages.saturating_sub(1)) } else { self.page.saturating_sub(1) };
        if page == self.page {
            return Vec::new();
        }
        self.page = page;
        vec![Command::Redraw(Refresh::Partial)]
    }
}

/// 勾選框：外框，勾了就填滿裡面
fn check_box(canvas: &mut Canvas, area: Rect, checked: bool) {
    let center = area.center();
    let frame = Rect::sized(center.x - quotient(BOX, 2), center.y - quotient(BOX, 2), BOX, BOX);
    canvas.fill_rect(frame, BLACK);
    canvas.fill_rect(frame.inset(BOX_BORDER), WHITE);
    if checked {
        canvas.fill_rect(frame.inset(BOX_BORDER * 3), BLACK);
    }
}

impl Screen for FilterPicker {
    fn shows_status(&self) -> bool {
        true
    }

    fn draw(&mut self, canvas: &mut Canvas, context: &Context) {
        self.hits.clear();
        let (bar, below) = canvas.rect().split_top(BAR_HEIGHT);
        let (list, bottom) = below.split_bottom(BAR_HEIGHT);
        let title = self.field.clone().unwrap_or_else(|| "篩選".to_owned());
        top_bar(canvas, context, bar, (Some(Target::Back), &title), &[], &mut self.hits);
        let rows = self.rows(context);
        let per_page = index(quotient(list.height(), MENU_ROW)).max(1);
        self.pages = quotient_usize(rows.len() + per_page - 1, per_page).max(1);
        self.page = self.page.min(self.pages - 1);
        let mut remaining = list;
        for (position, row) in rows.iter().enumerate().skip(self.page * per_page).take(per_page) {
            let (area, after) = remaining.split_top(MENU_ROW);
            remaining = after;
            let inner = area.inset_horizontal(PADDING);
            match row {
                Row::Clear(text) => {
                    label(canvas, &context.font, text, inner, (BODY_SIZE, BLACK, Align::Left));
                }
                Row::Field(name, chosen) => {
                    let (left, right) = inner.split_left(quotient(inner.width(), 2));
                    label(canvas, &context.font, name, left, (BODY_SIZE, BLACK, Align::Left));
                    let shown = if chosen.is_empty() { "全部" } else { chosen.as_str() };
                    label(canvas, &context.font, shown, right, (SMALL_SIZE, GRAY, Align::Right));
                }
                Row::Value { value, count, checked } => {
                    let (text, mark) = inner.split_right(BOX + PADDING);
                    label(
                        canvas,
                        &context.font,
                        &format!("{}（{count}）", shown(value)),
                        text,
                        (BODY_SIZE, BLACK, Align::Left),
                    );
                    check_box(canvas, mark, *checked);
                }
            }
            canvas.fill_rect(area.split_bottom(THIN).1.inset_horizontal(PADDING), LIGHT_GRAY);
            self.hits.push(area, Target::Row(position));
        }
        let info = if self.draft.is_active() { self.draft.label() } else { "不篩選".to_owned() };
        pager(
            canvas,
            context,
            bottom,
            (&info, self.page, self.pages),
            (Target::Previous, Target::Next),
            &mut self.hits,
        );
    }

    fn handle(&mut self, gesture: Gesture, context: &mut Context, _canvas: &mut Canvas) -> Vec<Command> {
        match gesture {
            Gesture::Tap(point) => match self.hits.find(point).map(|(_, target)| target) {
                Some(Target::Back) => self.back(),
                Some(Target::Row(position)) => {
                    self.rows(context).into_iter().nth(position).map_or_else(Vec::new, |row| self.pick(row))
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn picker() -> FilterPicker {
        FilterPicker::new(Filter::one("書櫃", "小說"))
    }

    #[test]
    fn values_toggle_and_back_applies_from_the_field_list() {
        let mut picker = picker();
        picker.pick(Row::Field("書櫃".to_owned(), String::new()));
        assert_eq!(picker.field.as_deref(), Some("書櫃"));
        picker.pick(Row::Value { value: "長篇".to_owned(), count: 1, checked: false });
        picker.pick(Row::Value { value: "小說".to_owned(), count: 2, checked: true });
        assert_eq!(picker.draft.chosen("書櫃"), ["長篇"]);
        assert!(matches!(picker.back().as_slice(), [Command::Redraw(_)]), "第二層返回只回到欄位清單");
        assert_eq!(picker.field, None);
        let commands = picker.back();
        assert!(matches!(commands.as_slice(), [Command::Pop, Command::Act(Action::Filter(filter))]
            if *filter == Filter::one("書櫃", "長篇")));
    }

    #[test]
    fn clear_rows_drop_one_field_or_everything() {
        let mut picker = picker();
        picker.draft.toggle("作者", "甲");
        picker.field = Some("書櫃".to_owned());
        picker.pick(Row::Clear(String::new()));
        assert_eq!(picker.draft, Filter::one("作者", "甲"));
        picker.field = None;
        picker.pick(Row::Clear(String::new()));
        assert!(!picker.draft.is_active());
    }
}
