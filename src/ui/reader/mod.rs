//! 閱讀畫面：點左三分之一往前翻、右三分之一往後翻、中間叫出上方列（返回、書籤）與下方的
//! 進度條（點一下或滑過去跳到那裡）和分頁列（目錄、顯示調整、燈光調整、旋轉、跳轉）。
//! PDF 用手寫筆一碰就進入手寫模式（`App::input`），叫出的上下列同時收起來。
//! 跳轉標記（讀譜用）見 `jumps`：頁尾的按鈕點了跳到另一頁。
//! 翻頁用灰階局部更新，每翻幾頁（設定）全畫面閃一次清殘影；每次翻頁都存進度。

mod bookmarks;
pub mod contents;
pub mod document;
pub mod epub;
mod jumps;
pub mod pdf;
mod queue;
mod tabs;
#[cfg(test)]
mod tests;

use std::mem;

use contents::Contents;
use document::{Document, Inked, Pen};
use epub::EpubDocument;
use jumps::{Naming, button_row};
use pdf::PdfDocument;
use queue::Queue;
pub use queue::open_piece;
use tabs::{Target, configured_tabs};

use crate::app::{Action, Command, Context, Refresh, Screen};
use crate::base::geometry::{Point, Rect};
use crate::base::numeric::{quotient, round};
use crate::data::library::{Book, Kind, Position, Progress};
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
/// 黑白模式下比這個深的畫成黑色（偏高一點，反鋸齒的細筆畫才不會斷）
const INK_BELOW: u8 = 0xA0;
/// 頁面上方的留白
const TOP_MARGIN: i32 = 72;
/// 標記模式的上方列
const MARKING_TITLE: &str = "翻到要跳去的地方";
/// 手寫模式時頁尾左邊的提示
const HANDWRITING_HINT: &str = "手寫模式：觸控關閉，按翻頁鍵結束";
/// 觸控鎖定時頁尾左邊的提示
const LOCKED_HINT: &str = "觸控已鎖定，按電源鍵解除";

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
    /// 從演出清單打開的：翻過頭尾接前後的曲子
    queue: Option<Queue>,
}

/// 打開書庫裡的書，停在上次讀到的地方
///
/// # Errors
/// 書不在書庫裡、格式還不支援或打不開時回傳原因
pub fn open(id: &str, context: &Context) -> Result<Reader, String> {
    let mut reader = open_with(id, context)?;
    if let Some(position) = reader.progress.position {
        reader.document.go_to(position, Rect::default(), context);
    }
    Ok(reader)
}

fn document_of(book: &Book, context: &Context) -> Result<Box<dyn Document>, String> {
    let path = context.library.absolute_path(book);
    Ok(match book.kind {
        Kind::Epub => Box::new(EpubDocument::new(Epub::open(&path)?)),
        Kind::Pdf => Box::new(PdfDocument::open(PdfFile::open(&path, context.font.path())?, &book.id, context)?),
    })
}

/// 打開書庫裡的書，停在第一頁
fn open_with(id: &str, context: &Context) -> Result<Reader, String> {
    let book = context.library.book(id).ok_or("書庫裡沒有這本書")?.clone();
    let document = document_of(&book, context)?;
    let progress = context.library.progress.get(id).cloned().unwrap_or_default();
    Ok(Reader {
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
        queue: None,
    })
}

#[expect(clippy::multiple_inherent_impl, reason = "跳轉標記的方法在 jumps.rs，這個檔才不會超過 400 行")]
impl Reader {
    fn frame(&self, context: &Context) -> Rect {
        self.frame_for(self.document.full_bleed(), context)
    }

    const fn frame_for(&self, full_bleed: bool, context: &Context) -> Rect {
        if full_bleed {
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
            return self.cross(forward, context);
        }
        self.turned(context)
    }

    /// 換到新的一頁之後：存進度，決定怎麼更新螢幕
    fn turned(&mut self, context: &mut Context) -> Vec<Command> {
        // 標記模式翻頁是在找要跳去的地方，上下列留著
        self.chrome = self.marking.is_some();
        self.save(context);
        self.turns += 1;
        let every = context.settings.full_refresh_every;
        let refresh = if every > 0 && self.turns >= every {
            self.turns = 0;
            Refresh::Full
        } else if self.monochrome(context) {
            Refresh::Fast
        } else {
            Refresh::Partial
        };
        vec![Command::Redraw(refresh)]
    }

    /// 這頁要不要只用黑白畫：叫出上下列時照常用灰階
    fn monochrome(&self, context: &Context) -> bool {
        context.settings.mono_text && !self.chrome && self.document.monochrome()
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
            Target::Progress => {
                let frame = self.frame(context);
                self.document.go_to_fraction(fraction_at(self.track, point.x), frame, context);
                self.save(context);
                vec![Command::Redraw(Refresh::Partial)]
            }
            Target::Lock => {
                self.chrome = false;
                vec![Command::Act(Action::LockTouch)]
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
            Target::Jumps => vec![Command::Act(Action::ShowJumps)],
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
        let hint =
            if context.handwriting { Some(HANDWRITING_HINT) } else { context.touch_locked.then_some(LOCKED_HINT) };
        if let Some(hint) = hint {
            label(canvas, &context.font, hint, left, (SMALL_SIZE, BLACK, Align::Left));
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
        // 存不了就放棄這一次（不留記錄）；下一次翻頁後會再寫
        let _ignored: Result<(), String> = self.progress.save(&context.paths.data, &self.book.id);
    }

    fn idle(&mut self, context: &Context) {
        let frame = self.frame(context);
        let targets = self.jump_targets(context);
        self.document.prepare(frame, context, &targets);
        self.prepare_neighbour(context);
    }

    fn busy(&mut self) -> bool {
        self.document.busy() || self.queue_busy()
    }

    fn draw(&mut self, canvas: &mut Canvas, context: &Context) {
        self.screen = canvas.rect();
        self.hits.clear();
        let frame = self.frame(context);
        self.document.draw(canvas, frame, context);
        self.draw_footer(canvas, context);
        if self.monochrome(context) {
            canvas.threshold(INK_BELOW);
        }
        if self.chrome {
            let bookmark = if self.bookmarked(context).is_some() { Icon::BookmarkFilled } else { Icon::Bookmark };
            let buttons = vec![(Icon::Lock, Target::Lock), (bookmark, Target::Bookmark)];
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

    fn start_handwriting(&mut self) {
        self.chrome = false;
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
                let contents =
                    Contents::new(entries, self.document.current_entry()).with_buttons(bookmarks::list_buttons(0));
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
            Action::AddJump => self.start_marking(),
            Action::RenameJump(index) => self.rename_jump(index),
            Action::DeleteJump(index) => self.delete_jump(index, context),
            Action::Sort(_)
            | Action::ShowFilter
            | Action::Filter(_)
            | Action::Rotate
            | Action::Flip
            | Action::Light(_)
            | Action::SaveSettings
            | Action::Open(_)
            | Action::OpenPiece(..)
            | Action::ToggleSetlist
            | Action::Exit
            | Action::Reboot
            | Action::ShareUsb
            | Action::LockTouch
            | Action::TogglePowerSaving => Vec::new(),
        }
    }
}
