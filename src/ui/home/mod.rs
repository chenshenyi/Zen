//! 書庫首頁：依設定篩選、排序的書單，分頁；上方有篩選、排序與主選單。排序與篩選都可以用自訂欄位。

pub mod rows;

use crate::app::{Action, Command, Context, Refresh, Screen};
use crate::base::geometry::Rect;
use crate::base::numeric::{index, quotient, quotient_usize};
use crate::data::library::order;
use crate::data::settings::{Filter, Sort, SortBy};
use crate::input::Button;
use crate::input::gesture::{Direction, Gesture};
use crate::render::graphics::Canvas;
use crate::render::icons::Icon;
use crate::ui::overlays::light::LightDialog;
use crate::ui::overlays::menu::{Menu, MenuItem};
use crate::ui::overlays::notice::Notice;
use crate::ui::reader;
use crate::ui::reader::contents::Contents;
use crate::ui::theme::{BAR_HEIGHT, BLACK, BODY_SIZE, GRAY, PADDING, ROW_HEIGHT, SMALL_SIZE};
use crate::ui::widgets::bar::{pager, top_bar};
use crate::ui::widgets::hits::Hits;
use crate::ui::widgets::text::{Align, label};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    Filter,
    Sort,
    Menu,
    Book(String),
    Previous,
    Next,
}

#[derive(Debug, Default)]
pub struct Home {
    page: usize,
    pages: usize,
    hits: Hits<Target>,
}

impl Home {
    fn turn(&mut self, forward: bool) -> Vec<Command> {
        let page =
            if forward { (self.page + 1).min(self.pages.saturating_sub(1)) } else { self.page.saturating_sub(1) };
        if page == self.page {
            return Vec::new();
        }
        self.page = page;
        vec![Command::Redraw(Refresh::Partial)]
    }

    fn tap(&mut self, target: Target, rect: Rect, context: &Context) -> Vec<Command> {
        match target {
            Target::Sort => {
                let current = &context.settings.sort;
                let keep = |sort: Sort| Sort { descending: current.descending, ..sort };
                let mut choices = vec![
                    ("最近閱讀".to_owned(), keep(Sort::default())),
                    ("加入時間".to_owned(), keep(Sort { by: SortBy::Added, ..Sort::default() })),
                    ("檔名".to_owned(), keep(Sort { by: SortBy::File, ..Sort::default() })),
                ];
                choices.extend(
                    context.library.fields.iter().map(|field| (field.name.clone(), keep(Sort::field(&field.name)))),
                );
                let mut items: Vec<MenuItem> = choices
                    .into_iter()
                    .map(|(name, sort)| {
                        let checked = sort.by == current.by && sort.field == current.field;
                        MenuItem::new(&name, None, Action::Sort(sort)).checked(checked)
                    })
                    .collect();
                let reversed = Sort { descending: !current.descending, ..current.clone() };
                items.push(MenuItem::new("反向", None, Action::Sort(reversed)).checked(current.descending));
                vec![Command::Push(Box::new(Menu::new(items, rect)))]
            }
            Target::Filter => vec![Command::Act(Action::ShowFilter)],
            Target::Menu => {
                let items = vec![
                    MenuItem::new("前光", Some(Icon::Light), Action::ShowLight),
                    MenuItem::new("旋轉螢幕", Some(Icon::Rotate), Action::Rotate),
                    MenuItem::new("翻轉螢幕", Some(Icon::Flip), Action::Flip),
                    MenuItem::new("重新找書", Some(Icon::Book), Action::RescanLibrary),
                    MenuItem::new("連線到電腦", Some(Icon::Usb), Action::ShareUsb),
                    MenuItem::new("重新開機", Some(Icon::Power), Action::Reboot),
                    MenuItem::new("離開 Zen", Some(Icon::Exit), Action::Exit),
                ];
                vec![Command::Push(Box::new(Menu::new(items, rect)))]
            }
            Target::Book(id) => vec![Command::Act(Action::Open(id))],
            Target::Previous => self.turn(false),
            Target::Next => self.turn(true),
        }
    }
}

impl Screen for Home {
    fn draw(&mut self, canvas: &mut Canvas, context: &Context) {
        self.hits.clear();
        let (bar, below) = canvas.rect().split_top(BAR_HEIGHT);
        let (list, bottom) = below.split_bottom(BAR_HEIGHT);
        top_bar(
            canvas,
            context,
            bar,
            (None, "書庫"),
            &[(Icon::Filter, Target::Filter), (Icon::Sort, Target::Sort), (Icon::Menu, Target::Menu)],
            &mut self.hits,
        );
        let books = order::arranged(&context.library, &context.settings.sort, &context.settings.filter);
        let per_page = index(quotient(list.height(), ROW_HEIGHT)).max(1);
        self.pages = quotient_usize(books.len() + per_page - 1, per_page).max(1);
        self.page = self.page.min(self.pages - 1);
        let mut remaining = list;
        let shown: Vec<_> = books.iter().skip(self.page * per_page).take(per_page).collect();
        for (position, book) in shown.iter().enumerate() {
            let (row, after) = remaining.split_top(ROW_HEIGHT);
            remaining = after;
            rows::book_row(canvas, context, row, book, position + 1 == shown.len());
            self.hits.push(row, Target::Book(book.id.clone()));
        }
        if books.is_empty() {
            let filtered = context.settings.filter.is_active();
            let hint = list.split_top(quotient(list.height(), 3)).1;
            label(
                canvas,
                &context.font,
                if filtered { "沒有符合篩選的書" } else { "書庫裡還沒有書" },
                hint.split_top(BAR_HEIGHT).0,
                (BODY_SIZE, BLACK, Align::Center),
            );
            let detail = hint.split_top(BAR_HEIGHT).1.split_top(BAR_HEIGHT).0.inset_horizontal(PADDING);
            label(
                canvas,
                &context.font,
                if filtered {
                    "點上方的篩選換一個條件"
                } else {
                    "用 Zen Management 匯入書，再從選單「重新找書」"
                },
                detail,
                (SMALL_SIZE, GRAY, Align::Center),
            );
        }
        let filter = &context.settings.filter;
        let shown_filter =
            if filter.is_active() { format!("　{}：{}", filter.field, filter.value) } else { String::new() };
        let info = format!("{} 本　依{}排序{shown_filter}", books.len(), context.settings.sort.label());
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
            Gesture::Tap(point) => match self.hits.find(point) {
                Some((rect, target)) => self.tap(target, rect, context),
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
            | Gesture::Orientation(_) => Vec::new(),
        }
    }

    fn act(&mut self, action: Action, context: &mut Context) -> Vec<Command> {
        match action {
            Action::Sort(sort) => {
                context.settings.sort = sort;
                context.save_settings();
                self.page = 0;
                vec![Command::Redraw(Refresh::Partial)]
            }
            Action::Filter(filter) => {
                context.settings.filter = filter;
                context.save_settings();
                self.page = 0;
                vec![Command::Redraw(Refresh::Partial)]
            }
            Action::ShowFilter => vec![filter_fields(context)],
            Action::PickFilterField(field) => vec![filter_values(context, &field)],
            Action::ShowLight => vec![Command::Push(Box::new(LightDialog::default()))],
            Action::RescanLibrary => {
                context.rescan();
                vec![Command::Redraw(Refresh::Partial)]
            }
            Action::Open(id) => match reader::open(&id, context) {
                Ok(reader) => vec![Command::Push(Box::new(reader))],
                Err(error) => vec![Command::Push(Box::new(Notice::new("打不開這本書", &error)))],
            },
            Action::Rotate
            | Action::Flip
            | Action::Light(_)
            | Action::SaveSettings
            | Action::Exit
            | Action::Reboot
            | Action::ShareUsb
            | Action::ShowContents
            | Action::GoToEntry(_)
            | Action::ShowDisplay
            | Action::NameJump(_)
            | Action::RenameJump(_)
            | Action::DeleteJump(_)
            | Action::Handwriting => Vec::new(),
        }
    }
}

/// 篩選的第一層：選一個欄位
fn filter_fields(context: &Context) -> Command {
    let current = &context.settings.filter;
    let mut choices = vec![("不篩選".to_owned(), Action::Filter(Filter::default()))];
    choices.extend(
        context.library.fields.iter().map(|field| (field.name.clone(), Action::PickFilterField(field.name.clone()))),
    );
    let selected =
        if current.is_active() { choices.iter().position(|(name, _)| *name == current.field) } else { Some(0) };
    Command::Push(Box::new(Contents::choices("篩選", choices, selected)))
}

/// 篩選的第二層：這個欄位出現過的值
fn filter_values(context: &Context, field: &str) -> Command {
    let current = &context.settings.filter;
    let mut choices = vec![("全部".to_owned(), Action::Filter(Filter::default()))];
    choices.extend(order::values_of(&context.library, field).into_iter().map(|(value, count)| {
        let filter = Filter { field: field.to_owned(), value: value.clone() };
        (format!("{value}（{count}）"), Action::Filter(filter))
    }));
    let chosen = Action::Filter(current.clone());
    let selected = choices.iter().position(|(_, choice)| *choice == chosen);
    Command::Push(Box::new(Contents::choices(field, choices, selected)))
}
