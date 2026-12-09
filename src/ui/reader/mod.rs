//! 閱讀畫面：點左三分之一往前翻、右三分之一往後翻、中間叫出上方列（返回、書籤、手寫）與下方的
//! 進度條（點一下或滑過去跳到那裡）和分頁列（目錄、顯示調整、燈光調整、旋轉、跳轉）。
//! 跳轉標記（讀譜用）見 `jumps`：頁尾的按鈕點了跳到另一頁。
//! 翻頁用灰階局部更新，每翻幾頁（設定）全畫面閃一次清殘影；每次翻頁都存進度。

mod bookmarks;
pub mod contents;
pub mod document;
pub mod epub;
mod jumps;
pub mod pdf;
#[cfg(test)]
mod tests;

use std::mem;

use contents::Contents;
use document::{Document, Inked, Pen};
use epub::EpubDocument;
use jumps::{Naming, button_row};
use pdf::PdfDocument;

use crate::app::{Action, Command, Context, Refresh, Screen};
use crate::base::geometry::{Point, Rect};
use crate::base::log::warn;
use crate::base::numeric::{quotient, round};
use crate::data::library::{Book, Kind, Position, Progress};
use crate::data::settings::{DEFAULT_TABS, MAX_TABS};
use crate::document::epub::Epub;
use crate::document::pdf::PdfFile;
use crate::input::Button;
use crate::input::gesture::{Direction, Gesture};
use crate::render::graphics::Canvas;
use crate::render::icons::Icon;
use crate::ui::overlays::display::DisplayDialog;
use crate::ui::overlays::light::LightDialog;
use crate::ui::theme::{BAR_HEIGHT, BLACK, GRAY, SMALL_SIZE};
use crate::ui::widgets::bar::top_bar;
use crate::ui::widgets::hits::Hits;
use crate::ui::widgets::tabs::{fraction_at, progress_bar, tab_bar};
use crate::ui::widgets::text::{Align, label};

/// 頁尾（位置與進度）的高度
const FOOTER: i32 = 84;
/// 頁面上方的留白
const TOP_MARGIN: i32 = 72;
/// 標記模式的上方列
const MARKING_TITLE: &str = "翻到要跳去的地方";
/// 手寫模式時頁尾左邊的提示
const HANDWRITING_HINT: &str = "手寫模式：觸控關閉，按翻頁鍵結束";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Back,
    Bookmark,
    Handwriting,
    Progress,
    Contents,
    Bookmarks,
    Display,
    Light,
    Rotate,
    Flip,
    /// 進入標記模式；標記模式的分頁列：確認、取消
    Jumps,
    ConfirmMark,
    CancelMark,
    /// 頁尾的跳轉標記（第幾個）
    Jump(usize),
}

/// 分頁列的一個按鈕
type Tab = (Icon, &'static str, Target);

const fn tab(name: &str) -> Option<Tab> {
    Some(match name.as_bytes() {
        b"contents" => (Icon::Contents, "目錄", Target::Contents),
        b"bookmarks" => (Icon::BookmarkFilled, "書籤", Target::Bookmarks),
        b"display" => (Icon::TextSize, "顯示調整", Target::Display),
        b"light" => (Icon::Light, "燈光調整", Target::Light),
        b"rotate" => (Icon::Rotate, "旋轉", Target::Rotate),
        b"flip" => (Icon::Flip, "翻轉", Target::Flip),
        b"jumps" => (Icon::Jump, "跳轉", Target::Jumps),
        _ => return None,
    })
}

/// 設定裡的分頁列（`tabs`）：不認得的與重複的略過、最多 `MAX_TABS` 個；一個都沒有時用預設
fn configured_tabs(names: &[String]) -> Vec<Tab> {
    let mut tabs: Vec<Tab> = Vec::new();
    for found in names.iter().filter_map(|name| tab(name.trim())) {
        if tabs.len() < MAX_TABS && !tabs.iter().any(|(_, _, target)| *target == found.2) {
            tabs.push(found);
        }
    }
    if tabs.is_empty() {
        return DEFAULT_TABS.iter().filter_map(|name| tab(name)).collect();
    }
    tabs
}

#[derive(Debug)]
pub struct Reader {
    book: Book,
    /// 上方列顯示的書名
    title: String,
    document: Box<dyn Document>,
    progress: Progress,
    chrome: bool,
    /// 筆身的橡皮擦鍵按著
    erasing: bool,
    /// 上次全畫面更新後翻了幾頁
    turns: u32,
    screen: Rect,
    /// 進度條的軌道（點的位置換成比例）
    track: Rect,
    hits: Hits<Target>,
    /// 標記模式：標記要放的那頁（翻去選要跳到哪裡，確認或取消後回來）
    marking: Option<Position>,
    /// 正在選名稱的標記
    naming: Option<Naming>,
    /// 進度改過、還沒寫檔（`Screen::persist`）
    progress_unsaved: bool,
    /// 手指一碰到就跳了的標記（第幾個）：這次抬起時的點一下、長按或滑動不再處理
    pressed_jump: Option<usize>,
}

/// 打開書庫裡的書
///
/// # Errors
/// 書不在書庫裡、格式還不支援或打不開時回傳原因
pub fn open(id: &str, context: &Context) -> Result<Reader, String> {
    let book = context.library.book(id).ok_or("書庫裡沒有這本書")?.clone();
    let path = context.library.absolute_path(&book);
    let document: Box<dyn Document> = match book.kind {
        Kind::Epub => Box::new(EpubDocument::new(Epub::open(&path)?)),
        Kind::Pdf => Box::new(PdfDocument::open(PdfFile::open(&path, context.font.path())?, id, context)?),
    };
    let progress = context.library.progress.get(id).cloned().unwrap_or_default();
    let mut reader = Reader {
        title: context.library.title(&book),
        book,
        document,
        progress,
        chrome: false,
        erasing: false,
        turns: 0,
        screen: Rect::default(),
        track: Rect::default(),
        hits: Hits::default(),
        marking: None,
        naming: None,
        progress_unsaved: false,
        pressed_jump: None,
    };
    if let Some(position) = reader.progress.position {
        reader.document.go_to(position, Rect::default(), context);
    }
    Ok(reader)
}

#[expect(clippy::multiple_inherent_impl, reason = "跳轉標記的方法在 jumps.rs，這個檔才不會超過 400 行")]
impl Reader {
    fn frame(&self, context: &Context) -> Rect {
        if self.document.full_bleed() {
            return Rect::new(self.screen.left, self.screen.top, self.screen.right, self.screen.bottom - FOOTER);
        }
        let margin = context.settings.margin;
        Rect::new(
            self.screen.left + margin,
            self.screen.top + TOP_MARGIN,
            self.screen.right - margin,
            self.screen.bottom - FOOTER,
        )
    }

    /// 記下目前的進度（書庫馬上看得到）；寫檔等閒下來再做（`Screen::persist`），翻頁不用等寫檔
    fn save(&mut self, context: &mut Context) {
        self.progress.position = Some(self.document.position());
        self.progress.fraction = self.document.fraction();
        self.progress.opened = context.now;
        self.progress.finished = self.progress.finished || self.document.at_end();
        self.progress_unsaved = true;
        context.library.progress.insert(self.book.id.clone(), self.progress.clone());
    }

    /// 直排的書往左翻下一頁：點左邊、往右滑是下一頁（PDF 不重排，照常）
    fn leftward(&self, context: &Context) -> bool {
        context.settings.vertical && !self.document.full_bleed()
    }

    fn turn(&mut self, forward: bool, context: &mut Context) -> Vec<Command> {
        let frame = self.frame(context);
        if !self.document.turn(forward, frame, context) {
            return Vec::new();
        }
        // 標記模式翻頁是在找要跳去的地方，上下列留著
        self.chrome = self.marking.is_some();
        self.save(context);
        self.turns += 1;
        let every = context.settings.full_refresh_every;
        let refresh = if every > 0 && self.turns >= every {
            self.turns = 0;
            Refresh::Full
        } else {
            Refresh::Partial
        };
        vec![Command::Redraw(refresh)]
    }

    fn bookmarked(&self, context: &Context) -> Option<usize> {
        let frame = self.frame(context);
        self.progress.bookmarks.iter().position(|mark| self.document.shows(*mark, frame, context))
    }

    fn tap(&mut self, target: Target, point: Point, context: &mut Context) -> Vec<Command> {
        match target {
            Target::Back => {
                if self.marking.is_some() {
                    return self.cancel_marking(context);
                }
                self.save(context);
                vec![Command::Pop]
            }
            Target::Contents => vec![Command::Act(Action::ShowContents)],
            Target::Bookmarks => vec![Command::Act(Action::ShowBookmarks)],
            Target::Bookmark => {
                match self.bookmarked(context) {
                    Some(found) => {
                        self.progress.bookmarks.remove(found);
                    }
                    None => {
                        self.progress.toggle_bookmark(self.document.position());
                    }
                }
                self.save(context);
                vec![Command::Redraw(Refresh::Fast)]
            }
            Target::Handwriting => {
                self.chrome = false;
                vec![Command::Act(Action::Handwriting)]
            }
            Target::Progress => {
                let frame = self.frame(context);
                self.document.go_to_fraction(fraction_at(self.track, point.x), frame, context);
                self.save(context);
                vec![Command::Redraw(Refresh::Partial)]
            }
            Target::Display => {
                self.chrome = false;
                vec![Command::Act(Action::ShowDisplay)]
            }
            Target::Light => {
                self.chrome = false;
                vec![Command::Act(Action::ShowLight)]
            }
            Target::Rotate => vec![Command::Act(Action::Rotate)],
            Target::Flip => vec![Command::Act(Action::Flip)],
            Target::Jumps => self.start_marking(),
            Target::ConfirmMark => self.confirm_mark(),
            Target::CancelMark => self.cancel_marking(context),
            Target::Jump(index) => self.jump(index, context),
        }
    }

    fn draw_footer(&mut self, canvas: &mut Canvas, context: &Context) {
        let margin = context.settings.margin;
        let footer = Rect::new(
            self.screen.left + margin,
            self.screen.bottom - FOOTER,
            self.screen.right - margin,
            self.screen.bottom - quotient(FOOTER, 4),
        );
        let percent = (self.document.fraction() * 100.0).clamp(0.0, 100.0);
        let right = format!("{}　{}%", self.document.location(), round(percent.floor()));
        let width = label(canvas, &context.font, &right, footer, (SMALL_SIZE, GRAY, Align::Right));
        let left = footer.split_right(width + margin).0;
        if context.handwriting {
            label(canvas, &context.font, HANDWRITING_HINT, left, (SMALL_SIZE, BLACK, Align::Left));
            return;
        }
        let row = button_row(Rect::new(left.left, self.screen.bottom - FOOTER, left.right, self.screen.bottom), FOOTER);
        if self.draw_jumps(canvas, context, row) {
            return;
        }
        let chapter = self.document.current_entry().and_then(|at| self.document.contents().into_iter().nth(at));
        if let Some(entry) = chapter {
            label(canvas, &context.font, &entry.title, left, (SMALL_SIZE, GRAY, Align::Left));
        }
    }
}

impl Screen for Reader {
    fn unsaved(&self) -> bool {
        self.progress_unsaved || self.document.unsaved()
    }

    fn persist(&mut self, context: &mut Context) {
        self.document.persist();
        if !mem::take(&mut self.progress_unsaved) {
            return;
        }
        if let Err(error) = self.progress.save(&context.paths.data, &self.book.id) {
            warn(&format!("存不了閱讀進度：{error}"));
        }
    }

    fn idle(&mut self, context: &Context) {
        let frame = self.frame(context);
        let targets = self.jump_targets(context);
        self.document.prepare(frame, context, &targets);
    }

    fn draw(&mut self, canvas: &mut Canvas, context: &Context) {
        self.screen = canvas.rect();
        self.hits.clear();
        let frame = self.frame(context);
        self.document.draw(canvas, frame, context);
        self.draw_footer(canvas, context);
        if self.chrome {
            let bookmark = if self.bookmarked(context).is_some() { Icon::BookmarkFilled } else { Icon::Bookmark };
            let mut buttons = vec![(bookmark, Target::Bookmark)];
            if self.document.inks() {
                buttons.push((Icon::Pen, Target::Handwriting));
            }
            let marking = self.marking.is_some();
            let (title, buttons) = if marking { (MARKING_TITLE, Vec::new()) } else { (self.title.as_str(), buttons) };
            let bar = self.screen.split_top(BAR_HEIGHT).0;
            top_bar(canvas, context, bar, (Some(Target::Back), title), &buttons, &mut self.hits);
            let (rest, tabs) = self.screen.split_bottom(BAR_HEIGHT);
            let progress = rest.split_bottom(BAR_HEIGHT).1;
            let fraction = self.document.fraction();
            let percent = format!("{}%", round((fraction * 100.0).clamp(0.0, 100.0).floor()));
            let shown = (fraction, percent.as_str());
            self.track = progress_bar(canvas, context, progress, shown, Target::Progress, &mut self.hits);
            let tabs_list: &[(Icon, &str, Target)] = if marking {
                &[(Icon::Close, "取消", Target::CancelMark), (Icon::Jump, "確認標記", Target::ConfirmMark)]
            } else {
                &configured_tabs(&context.settings.tabs)
            };
            tab_bar(canvas, context, tabs, tabs_list, &mut self.hits);
        }
    }

    fn inks(&self) -> bool {
        self.document.inks()
    }

    fn handle(&mut self, gesture: Gesture, context: &mut Context, canvas: &mut Canvas) -> Vec<Command> {
        if self.after_pressed_jump(gesture) {
            return Vec::new();
        }
        match gesture {
            Gesture::Press(point) => self.press(point, context),
            Gesture::Tap(point) => {
                if self.chrome {
                    if let Some((_, target)) = self.hits.find(point) {
                        return self.tap(target, point, context);
                    }
                    if self.marking.is_none() {
                        self.chrome = false;
                        return vec![Command::Redraw(Refresh::Partial)];
                    }
                }
                let third = quotient(self.screen.width(), 3);
                let leftward = self.leftward(context);
                if point.x < self.screen.left + third {
                    self.turn(leftward, context)
                } else if point.x >= self.screen.right - third {
                    self.turn(!leftward, context)
                } else if self.chrome {
                    Vec::new()
                } else {
                    self.chrome = true;
                    vec![Command::Redraw(Refresh::Partial)]
                }
            }
            // 從進度條開始滑：放開的地方就是要跳去的位置
            Gesture::Swipe { start, end, .. }
                if self.chrome && matches!(self.hits.find(start), Some((_, Target::Progress))) =>
            {
                self.tap(Target::Progress, end, context)
            }
            Gesture::Swipe { direction: Direction::Left, .. } => self.turn(!self.leftward(context), context),
            Gesture::Swipe { direction: Direction::Right, .. } => self.turn(self.leftward(context), context),
            Gesture::Button { button: Button::Forward, pressed: false } => self.turn(true, context),
            Gesture::Button { button: Button::Backward, pressed: false } => self.turn(false, context),
            Gesture::Pen { phase, point, .. } => {
                let pen = Pen { phase, point, erase: self.erasing };
                match self.document.pen(pen, canvas, context) {
                    Inked::Nothing => Vec::new(),
                    Inked::Painted(rect) => vec![Command::Painted(rect, Refresh::Fast)],
                    Inked::Erased => vec![Command::Redraw(Refresh::Partial)],
                    Inked::Finished(rect) => vec![Command::Painted(rect, Refresh::Partial)],
                }
            }
            Gesture::Button { button: Button::Eraser, pressed } => {
                self.erasing = pressed;
                Vec::new()
            }
            Gesture::Hold(_) | Gesture::Swipe { .. } | Gesture::Button { .. } | Gesture::Orientation(_) => Vec::new(),
        }
    }

    fn act(&mut self, action: Action, context: &mut Context) -> Vec<Command> {
        let frame = self.frame(context);
        match action {
            Action::ShowContents => {
                // 沒有目錄也打開清單（寫「這本書沒有目錄」），上方列的書籤鍵照樣能切到書籤清單
                let entries = self.document.contents();
                let contents = Contents::new(entries, self.document.current_entry())
                    .with_buttons(vec![(Icon::Bookmark, Action::ShowBookmarks)]);
                vec![Command::Push(Box::new(contents))]
            }
            Action::ShowBookmarks => vec![self.bookmark_list(context)],
            Action::GoToBookmark(index) => {
                let Some(mark) = self.progress.bookmarks.get(index).copied() else { return Vec::new() };
                self.document.go_to(mark, frame, context);
                self.chrome = false;
                self.save(context);
                vec![Command::Redraw(Refresh::Full)]
            }
            Action::GoToEntry(entry) => {
                self.document.go_to_entry(entry, frame, context);
                self.chrome = false;
                self.save(context);
                vec![Command::Redraw(Refresh::Full)]
            }
            Action::ShowLight => vec![Command::Push(Box::new(LightDialog::default()))],
            Action::ShowDisplay => vec![Command::Push(Box::new(DisplayDialog::new(!self.document.full_bleed())))],
            Action::ShowJumps => vec![self.jump_list(context)],
            Action::EditJump(index) => self.jump_edit(index),
            Action::NameJump(name) => self.name_jump(name, context),
            Action::RenameJump(index) => self.rename_jump(index),
            Action::DeleteJump(index) => self.delete_jump(index, context),
            Action::Sort(_)
            | Action::ShowFilter
            | Action::Filter(_)
            | Action::Rotate
            | Action::Flip
            | Action::Light(_)
            | Action::SaveSettings
            | Action::RescanLibrary
            | Action::Open(_)
            | Action::Exit
            | Action::Reboot
            | Action::ShareUsb
            | Action::Handwriting => Vec::new(),
        }
    }
}
