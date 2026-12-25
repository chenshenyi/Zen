//! 書庫首頁：依設定篩選、排序的書單，分頁；上方有篩選、排序與主選單。排序與篩選都可以用自訂欄位。
//! 主選單可以換成演出清單模式（`setlist`）：先列演出，點進去照節與曲序，沒有篩選、排序。

pub mod filter;
pub mod rows;
mod setlist;

use crate::app::{Action, Command, Context, Refresh, Screen};
use crate::base::geometry::Rect;
use crate::base::numeric::{index, quotient, quotient_usize};
use crate::data::library::order;
use crate::data::settings::{Sort, SortBy, View};
use crate::input::Button;
use crate::input::gesture::{Direction, Gesture};
use crate::render::graphics::Canvas;
use crate::render::icons::Icon;
use crate::ui::overlays::light::LightDialog;
use crate::ui::overlays::menu::{Menu, MenuItem};
use crate::ui::overlays::notice::Notice;
use crate::ui::reader;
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
    Piece(usize, usize),
    Concert(usize),
    Back,
    Previous,
    Next,
}

#[derive(Debug, Default)]
pub struct Home {
    page: usize,
    pages: usize,
    /// 演出列表翻到第幾頁
    listed: usize,
    /// 打開的那一場，與它翻到第幾頁
    opened: Option<usize>,
    inside: usize,
    hits: Hits<Target>,
}

impl Home {
    fn turn(&mut self, forward: bool, view: View) -> Vec<Command> {
        let current = match view {
            View::Setlist if self.opened.is_some() => &mut self.inside,
            View::Setlist => &mut self.listed,
            View::Library => &mut self.page,
        };
        let page = if forward { (*current + 1).min(self.pages.saturating_sub(1)) } else { current.saturating_sub(1) };
        if page == *current {
            return Vec::new();
        }
        *current = page;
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
                // 第一項顯示目前的方向，點一下就換成另一個方向
                let reversed = Sort { descending: !current.descending, ..current.clone() };
                let direction = if current.descending { "順序：反序" } else { "順序：正序" };
                let mut items = vec![MenuItem::new(direction, None, Action::Sort(reversed))];
                items.extend(choices.into_iter().map(|(name, sort)| {
                    let checked = sort.by == current.by && sort.field == current.field;
                    MenuItem::new(&name, None, Action::Sort(sort)).checked(checked)
                }));
                vec![Command::Push(Box::new(Menu::new(items, rect)))]
            }
            Target::Filter => vec![Command::Act(Action::ShowFilter)],
            Target::Menu => {
                let listed = context.settings.view == View::Setlist;
                let items = vec![
                    MenuItem::new("前光", Some(Icon::Light), Action::ShowLight),
                    MenuItem::new("旋轉螢幕", Some(Icon::Rotate), Action::Rotate),
                    MenuItem::new("翻轉螢幕", Some(Icon::Flip), Action::Flip),
                    MenuItem::new("省電模式", Some(Icon::Battery), Action::TogglePowerSaving)
                        .checked(context.settings.power_saving),
                    MenuItem::new("演出清單", Some(Icon::Contents), Action::ToggleSetlist).checked(listed),
                    MenuItem::new("連線到電腦", Some(Icon::Usb), Action::ShareUsb),
                    MenuItem::new("重新開機", Some(Icon::Power), Action::Reboot),
                    MenuItem::new("離開 Zen", Some(Icon::Exit), Action::Exit),
                ];
                vec![Command::Push(Box::new(Menu::new(items, rect)))]
            }
            Target::Book(id) => vec![Command::Act(Action::Open(id))],
            Target::Piece(section, index) => vec![Command::Act(Action::OpenPiece(section, index))],
            Target::Concert(concert) => {
                self.opened = Some(concert);
                self.inside = 0;
                vec![Command::Redraw(Refresh::Partial)]
            }
            Target::Back => {
                self.opened = None;
                vec![Command::Redraw(Refresh::Partial)]
            }
            Target::Previous => self.turn(false, context.settings.view),
            Target::Next => self.turn(true, context.settings.view),
        }
    }
}

/// 書庫沒有書可列時的說明
fn empty_library(canvas: &mut Canvas, context: &Context, list: Rect) {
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
            "用 Zen 管理匯入書（接上電腦時加的書，拔線後 Zen 重開就會出現）"
        },
        detail,
        (SMALL_SIZE, GRAY, Align::Center),
    );
}

#[expect(clippy::multiple_inherent_impl, reason = "兩種首頁各一段")]
impl Home {
    fn draw_setlist(&mut self, canvas: &mut Canvas, context: &Context, bar: Rect, list: Rect, bottom: Rect) {
        let concerts = &context.library.setlist.concerts;
        let menu = [(Icon::Menu, Target::Menu)];
        if let Some((at, concert)) = self.opened.and_then(|at| Some((at, concerts.get(at)?))) {
            top_bar(canvas, context, bar, (Some(Target::Back), &concert.name), &menu, &mut self.hits);
            let pages = setlist::pages(context, concert, list.height());
            self.pages = pages.len().max(1);
            self.inside = self.inside.min(self.pages - 1);
            if let Some(lines) = pages.get(self.inside) {
                for (row, index) in setlist::draw(canvas, context, list, lines) {
                    self.hits.push(row, Target::Piece(at, index));
                }
            } else {
                empty_setlist(canvas, context, list, "這一場還沒有曲子");
            }
            let info = format!("{} 首", concert.pieces().count());
            self.turner(canvas, context, bottom, (&info, self.inside));
            return;
        }
        self.opened = None;
        top_bar(canvas, context, bar, (None, "演出清單"), &menu, &mut self.hits);
        let per_page = index(quotient(list.height(), ROW_HEIGHT)).max(1);
        self.pages = quotient_usize(concerts.len() + per_page - 1, per_page).max(1);
        self.listed = self.listed.min(self.pages - 1);
        let mut remaining = list;
        let first = self.listed * per_page;
        let shown = concerts.len().saturating_sub(first).min(per_page);
        for (position, (at, concert)) in concerts.iter().enumerate().skip(first).take(per_page).enumerate() {
            let (row, after) = remaining.split_top(ROW_HEIGHT);
            remaining = after;
            setlist::concert_row(canvas, context, row, concert, position + 1 == shown);
            self.hits.push(row, Target::Concert(at));
        }
        if concerts.is_empty() {
            empty_setlist(canvas, context, list, "演出清單是空的");
        }
        let info = format!("{} 場", concerts.len());
        self.turner(canvas, context, bottom, (&info, self.listed));
    }

    fn turner(&mut self, canvas: &mut Canvas, context: &Context, bottom: Rect, (info, page): (&str, usize)) {
        let targets = (Target::Previous, Target::Next);
        pager(canvas, context, bottom, (info, page, self.pages), targets, &mut self.hits);
    }
}

fn empty_setlist(canvas: &mut Canvas, context: &Context, list: Rect, text: &str) {
    let hint = list.split_top(quotient(list.height(), 3)).1.split_top(BAR_HEIGHT).0;
    label(canvas, &context.font, text, hint, (BODY_SIZE, BLACK, Align::Center));
}

impl Screen for Home {
    fn draw(&mut self, canvas: &mut Canvas, context: &Context) {
        self.hits.clear();
        let (bar, below) = canvas.rect().split_top(BAR_HEIGHT);
        let (list, bottom) = below.split_bottom(BAR_HEIGHT);
        if context.settings.view == View::Setlist {
            self.draw_setlist(canvas, context, bar, list, bottom);
            return;
        }
        // 切回書庫後，下次進演出清單從列表開始
        self.opened = None;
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
            empty_library(canvas, context, list);
        }
        let filter = &context.settings.filter;
        let shown_filter = if filter.is_active() { format!("　{}", filter.label()) } else { String::new() };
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
            | Gesture::Button { button: Button::Forward, pressed: false } => self.turn(true, context.settings.view),
            Gesture::Swipe { direction: Direction::Right, .. }
            | Gesture::Button { button: Button::Backward, pressed: false } => self.turn(false, context.settings.view),
            Gesture::Hold(_)
            | Gesture::Swipe { .. }
            | Gesture::Pen { .. }
            | Gesture::Button { .. }
            | Gesture::Orientation(_)
            | Gesture::Press(_) => Vec::new(),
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
            Action::ShowFilter => {
                vec![Command::Push(Box::new(filter::FilterPicker::new(context.settings.filter.clone())))]
            }
            Action::ShowLight => vec![Command::Push(Box::new(LightDialog::default()))],
            Action::Open(id) => match reader::open(&id, context) {
                Ok(reader) => vec![Command::Push(Box::new(reader))],
                Err(error) => vec![Command::Push(Box::new(Notice::new("打不開這本書", &error)))],
            },
            Action::OpenPiece(section, index) => match reader::open_piece(section, index, context) {
                Ok(reader) => vec![Command::Push(Box::new(reader))],
                Err(error) => vec![Command::Push(Box::new(Notice::new("打不開這本書", &error)))],
            },
            Action::Rotate
            | Action::ToggleSetlist
            | Action::Flip
            | Action::Light(_)
            | Action::SaveSettings
            | Action::Exit
            | Action::Reboot
            | Action::ShareUsb
            | Action::LockTouch
            | Action::TogglePowerSaving
            | Action::ShowContents
            | Action::GoToEntry(_)
            | Action::ShowBookmarks
            | Action::GoToBookmark(_)
            | Action::ShowDisplay
            | Action::NameJump(_)
            | Action::RenameJump(_)
            | Action::DeleteJump(_)
            | Action::ShowJumps
            | Action::AddJump
            | Action::EditJump(_) => Vec::new(),
        }
    }
}
