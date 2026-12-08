//! 閱讀畫面：點左三分之一往前翻、右三分之一往後翻、中間叫出上方列（返回、書籤、手寫）與下方的
//! 進度條（點一下跳過去）和分頁列（目錄、顯示調整、燈光調整、旋轉）。
//! 翻頁用灰階局部更新，每翻幾頁（設定）全畫面閃一次清殘影；每次翻頁都存進度。

pub mod contents;
pub mod document;
pub mod epub;
pub mod pdf;
#[cfg(test)]
mod tests;

use contents::Contents;
use document::{Document, Inked, Pen};
use epub::EpubDocument;
use pdf::PdfDocument;

use crate::app::{Action, Command, Context, Refresh, Screen};
use crate::base::geometry::{Point, Rect};
use crate::base::log::warn;
use crate::base::numeric::{quotient, round};
use crate::data::library::{Book, Kind, Progress};
use crate::document::epub::Epub;
use crate::document::pdf::PdfFile;
use crate::input::Button;
use crate::input::gesture::{Direction, Gesture};
use crate::render::graphics::Canvas;
use crate::render::icons::Icon;
use crate::ui::overlays::display::DisplayDialog;
use crate::ui::overlays::light::LightDialog;
use crate::ui::overlays::notice::Notice;
use crate::ui::theme::{BAR_HEIGHT, BLACK, GRAY, SMALL_SIZE};
use crate::ui::widgets::bar::top_bar;
use crate::ui::widgets::hits::Hits;
use crate::ui::widgets::tabs::{fraction_at, progress_bar, tab_bar};
use crate::ui::widgets::text::{Align, label};

/// 頁尾（位置與進度）的高度
const FOOTER: i32 = 84;
/// 頁面上方的留白
const TOP_MARGIN: i32 = 72;
/// 手寫模式時頁尾左邊的提示
const HANDWRITING_HINT: &str = "手寫模式：觸控關閉，按翻頁鍵結束";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Back,
    Bookmark,
    Handwriting,
    Progress,
    Contents,
    Display,
    Light,
    Rotate,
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
    };
    if let Some(position) = reader.progress.position {
        reader.document.go_to(position, Rect::default(), context);
    }
    Ok(reader)
}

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

    fn save(&mut self, context: &mut Context) {
        self.progress.position = Some(self.document.position());
        self.progress.fraction = self.document.fraction();
        self.progress.opened = context.now;
        self.progress.finished = self.progress.finished || self.document.at_end();
        if let Err(error) = self.progress.save(&context.paths.data, &self.book.id) {
            warn(&format!("存不了閱讀進度：{error}"));
        }
        context.library.progress.insert(self.book.id.clone(), self.progress.clone());
    }

    fn turn(&mut self, forward: bool, context: &mut Context) -> Vec<Command> {
        let frame = self.frame(context);
        if !self.document.turn(forward, frame, context) {
            return Vec::new();
        }
        self.chrome = false;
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
                self.save(context);
                vec![Command::Pop]
            }
            Target::Contents => vec![Command::Act(Action::ShowContents)],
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
        }
    }

    fn draw_footer(&self, canvas: &mut Canvas, context: &Context) {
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
        let chapter = self.document.current_entry().and_then(|at| self.document.contents().into_iter().nth(at));
        if let Some(entry) = chapter {
            label(canvas, &context.font, &entry.title, left, (SMALL_SIZE, GRAY, Align::Left));
        }
    }
}

impl Screen for Reader {
    fn idle(&mut self, context: &Context) {
        let frame = self.frame(context);
        self.document.prepare(frame, context);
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
            let bar = self.screen.split_top(BAR_HEIGHT).0;
            top_bar(canvas, context, bar, (Some(Target::Back), &self.title), &buttons, &mut self.hits);
            let (rest, tabs) = self.screen.split_bottom(BAR_HEIGHT);
            let progress = rest.split_bottom(BAR_HEIGHT).1;
            let fraction = self.document.fraction();
            let percent = format!("{}%", round((fraction * 100.0).clamp(0.0, 100.0).floor()));
            let shown = (fraction, percent.as_str());
            self.track = progress_bar(canvas, context, progress, shown, Target::Progress, &mut self.hits);
            let tabs_list = [
                (Icon::Contents, "目錄", Target::Contents),
                (Icon::TextSize, "顯示調整", Target::Display),
                (Icon::Light, "燈光調整", Target::Light),
                (Icon::Rotate, "旋轉", Target::Rotate),
            ];
            tab_bar(canvas, context, tabs, &tabs_list, &mut self.hits);
        }
    }

    fn inks(&self) -> bool {
        self.document.inks()
    }

    fn handle(&mut self, gesture: Gesture, context: &mut Context, canvas: &mut Canvas) -> Vec<Command> {
        match gesture {
            Gesture::Tap(point) => {
                if self.chrome {
                    if let Some((_, target)) = self.hits.find(point) {
                        return self.tap(target, point, context);
                    }
                    self.chrome = false;
                    return vec![Command::Redraw(Refresh::Partial)];
                }
                let third = quotient(self.screen.width(), 3);
                if point.x < self.screen.left + third {
                    self.turn(false, context)
                } else if point.x >= self.screen.right - third {
                    self.turn(true, context)
                } else {
                    self.chrome = true;
                    vec![Command::Redraw(Refresh::Partial)]
                }
            }
            Gesture::Swipe { direction: Direction::Left, .. }
            | Gesture::Button { button: Button::Forward, pressed: false } => self.turn(true, context),
            Gesture::Swipe { direction: Direction::Right, .. }
            | Gesture::Button { button: Button::Backward, pressed: false } => self.turn(false, context),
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
                let entries = self.document.contents();
                if entries.is_empty() {
                    return vec![Command::Push(Box::new(Notice::new("沒有目錄", "這本書沒有目錄或大綱。")))];
                }
                vec![Command::Push(Box::new(Contents::new(entries, self.document.current_entry())))]
            }
            Action::GoToEntry(entry) => {
                self.document.go_to_entry(entry, frame, context);
                self.chrome = false;
                self.save(context);
                vec![Command::Redraw(Refresh::Full)]
            }
            Action::ShowLight => vec![Command::Push(Box::new(LightDialog::default()))],
            Action::ShowDisplay => vec![Command::Push(Box::new(DisplayDialog::new(!self.document.full_bleed())))],
            Action::Sort(_)
            | Action::ShowFilter
            | Action::PickFilterField(_)
            | Action::Filter(_)
            | Action::Rotate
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
