//! 跳轉標記（讀譜用）：在一頁的頁尾放一個按鈕，點了跳到另一個地方。
//!
//! 分頁列的「跳轉」（或其他清單右上角的跳轉鍵）打開跳轉標記清單：第一項「新增跳轉標記」進入標記模式，
//! 記下目前這頁（標記放的地方）；用進度條、翻頁鍵或點左右翻到要跳去的地方，按「確認標記」選名稱
//! （預設是頁數，或反覆、D.S. 這類常用的），存好後回到原本那頁。其他項是已有的標記，點了改名或刪除。
//! 頁尾的標記手指一碰到就跳（不等抬起）。
//! 標記存在閱讀進度裡（`Progress::jumps`）。

use std::iter;

use super::bookmarks::list_buttons;
use super::{Reader, Target};
use crate::app::{Action, Command, Context, Refresh};
use crate::base::geometry::{Point, Rect};
use crate::base::numeric::{quotient, round};
use crate::data::library::{Jump, Position};
use crate::input::gesture::Gesture;
use crate::render::graphics::Canvas;
use crate::ui::overlays::notice::Notice;
use crate::ui::reader::contents::Contents;
use crate::ui::theme::{BLACK, PADDING, SMALL_SIZE, THICK, WHITE};
use crate::ui::widgets::text::{Align, label};

/// 除了頁數之外可選的名稱
pub const NAMES: [&str; 9] = ["反覆", "D.C.", "D.S.", "Coda", "Fine", "A 段", "B 段", "C 段", "D 段"];
/// 標記按鈕之間的空隙；按鈕至少這麼寬（演奏中要點得準，約 13 公釐）
const GAP: i32 = 24;
const MIN_WIDTH: i32 = 160;

/// 正在取名的標記
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Naming {
    New { from: Position, to: Position },
    Rename(usize),
}

/// 依跳去的地方取的預設名稱：PDF 是「第 N 頁」，EPUB 是百分比
fn default_name(to: Position, fraction: f32) -> String {
    match to {
        Position::Page { page } => format!("第 {} 頁", page + 1),
        Position::Text { .. } => format!("{}%", round((fraction * 100.0).clamp(0.0, 100.0).floor())),
    }
}

/// 選名稱的清單：預設名稱在最前面
fn name_list(first: String) -> Command {
    let choices = iter::once(first)
        .chain(NAMES.iter().map(|name| (*name).to_owned()))
        .map(|name| (name.clone(), Action::NameJump(name)))
        .collect();
    Command::Push(Box::new(Contents::choices("標記名稱", choices, Some(0))))
}

impl Reader {
    /// 進入標記模式：記下標記要放的這頁，上下列叫出來（翻頁用進度條、確認在分頁列）
    pub(super) fn start_marking(&mut self) -> Vec<Command> {
        self.marking = Some(self.document.position());
        self.chrome = true;
        vec![Command::Redraw(Refresh::Partial)]
    }

    /// 離開標記模式、回到標記放的那頁
    fn finish_marking(&mut self, context: &mut Context) {
        if let Some(origin) = self.marking.take() {
            let frame = self.frame(context);
            self.document.go_to(origin, frame, context);
        }
        self.chrome = false;
        self.save(context);
    }

    pub(super) fn cancel_marking(&mut self, context: &mut Context) -> Vec<Command> {
        self.finish_marking(context);
        vec![Command::Redraw(Refresh::Full)]
    }

    /// 「確認標記」：目前這頁就是要跳去的地方，接著選名稱
    pub(super) fn confirm_mark(&mut self) -> Vec<Command> {
        let Some(from) = self.marking else { return Vec::new() };
        let to = self.document.position();
        if to == from {
            let detail = "先用進度條、翻頁鍵或點畫面左右，翻到要跳去的地方，再按「確認標記」。";
            return vec![Command::Push(Box::new(Notice::new("還在同一頁", detail)))];
        }
        self.naming = Some(Naming::New { from, to });
        vec![name_list(default_name(to, self.document.fraction()))]
    }

    /// 選好名稱：新增的存起來並回到原本那頁；改名的直接換
    pub(super) fn name_jump(&mut self, name: String, context: &mut Context) -> Vec<Command> {
        match self.naming.take() {
            Some(Naming::New { from, to }) => {
                self.progress.jumps.push(Jump { from, to, name });
                self.finish_marking(context);
                vec![Command::Redraw(Refresh::Full)]
            }
            Some(Naming::Rename(index)) => {
                if let Some(jump) = self.progress.jumps.get_mut(index) {
                    jump.name = name;
                }
                self.save(context);
                vec![Command::Redraw(Refresh::Partial)]
            }
            None => Vec::new(),
        }
    }

    pub(super) fn rename_jump(&mut self, index: usize) -> Vec<Command> {
        let Some(jump) = self.progress.jumps.get(index) else { return Vec::new() };
        let first = match jump.to {
            Position::Page { .. } => default_name(jump.to, 0.0),
            Position::Text { .. } => jump.name.clone(),
        };
        self.naming = Some(Naming::Rename(index));
        vec![name_list(first)]
    }

    pub(super) fn delete_jump(&mut self, index: usize, context: &mut Context) -> Vec<Command> {
        if index < self.progress.jumps.len() {
            self.progress.jumps.remove(index);
            self.save(context);
        }
        vec![Command::Redraw(Refresh::Partial)]
    }

    /// 點了頁尾的標記：跳過去（像翻頁一樣存進度）
    pub(super) fn jump(&mut self, index: usize, context: &mut Context) -> Vec<Command> {
        let Some(to) = self.progress.jumps.get(index).map(|jump| jump.to) else { return Vec::new() };
        let frame = self.frame(context);
        self.document.go_to(to, frame, context);
        self.save(context);
        vec![Command::Redraw(Refresh::Partial)]
    }

    /// 手指碰到頁尾的標記（讀譜時趕時間）：一碰到就跳，不等抬起
    pub(super) fn press(&mut self, point: Point, context: &mut Context) -> Vec<Command> {
        match self.hits.find(point) {
            Some((_, Target::Jump(index))) if !self.chrome => {
                self.pressed_jump = Some(index);
                self.jump(index, context)
            }
            _ => Vec::new(),
        }
    }

    /// 碰到標記就跳了：這次抬起時的點一下、長按或滑動略過（回傳 true）
    pub(super) const fn after_pressed_jump(&mut self, gesture: Gesture) -> bool {
        let lifted = matches!(gesture, Gesture::Tap(_) | Gesture::Hold(_) | Gesture::Swipe { .. });
        let skip = lifted && self.pressed_jump.is_some();
        if lifted {
            self.pressed_jump = None;
        }
        skip
    }

    /// 所有標記的清單：第一項新增，其他寫名稱、放在哪、跳到哪，點一項改名或刪除
    pub(super) fn jump_list(&mut self, context: &Context) -> Command {
        let here = self.jumps_here(context);
        let add = ("＋ 新增跳轉標記（從這頁跳出去）".to_owned(), Action::AddJump);
        let marks = (0..self.progress.jumps.len()).filter_map(|index| {
            let jump = self.progress.jumps.get(index)?.clone();
            let text =
                format!("{}：{} → {}", jump.name, self.document.describe(jump.from), self.document.describe(jump.to));
            Some((text, Action::EditJump(index)))
        });
        let choices = iter::once(add).chain(marks).collect();
        // 第一項是新增，標記從第二項開始
        let list =
            Contents::choices("跳轉標記", choices, here.first().map(|index| index + 1)).with_buttons(list_buttons(2));
        Command::Push(Box::new(list))
    }

    /// 選了清單裡的一個標記：改名或刪除
    pub(super) fn jump_edit(&self, index: usize) -> Vec<Command> {
        let Some(jump) = self.progress.jumps.get(index) else { return Vec::new() };
        let choices = vec![
            ("改名".to_owned(), Action::RenameJump(index)),
            (format!("刪除「{}」", jump.name), Action::DeleteJump(index)),
        ];
        vec![Command::Push(Box::new(Contents::choices(&jump.name, choices, None)))]
    }

    /// 目前這頁的標記（依加入的順序）
    fn jumps_here(&self, context: &Context) -> Vec<usize> {
        let frame = self.frame(context);
        (0..self.progress.jumps.len())
            .filter(|index| {
                self.progress.jumps.get(*index).is_some_and(|jump| self.document.shows(jump.from, frame, context))
            })
            .collect()
    }

    /// 這頁的標記要去的位置（預先準備用）
    pub(super) fn jump_targets(&self, context: &Context) -> Vec<Position> {
        self.jumps_here(context)
            .into_iter()
            .filter_map(|index| self.progress.jumps.get(index).map(|jump| jump.to))
            .collect()
    }

    /// 頁尾左邊由左到右畫這頁的標記（黑框白底的按鈕）；回傳有沒有標記。上下列開著時不收點擊（被蓋住）
    pub(super) fn draw_jumps(&mut self, canvas: &mut Canvas, context: &Context, area: Rect) -> bool {
        let here = self.jumps_here(context);
        let mut left = area.left;
        for index in &here {
            let Some(jump) = self.progress.jumps.get(*index) else { continue };
            let width = (round(context.font.width(&jump.name, SMALL_SIZE)) + PADDING).max(MIN_WIDTH);
            if left + width > area.right {
                break;
            }
            let button = Rect::new(left, area.top, left + width, area.bottom);
            canvas.fill_rect(button, BLACK);
            canvas.fill_rect(button.inset(THICK), WHITE);
            label(canvas, &context.font, &jump.name, button, (SMALL_SIZE, BLACK, Align::Center));
            if !self.chrome {
                self.hits.push(button, Target::Jump(*index));
            }
            left += width + GAP;
        }
        !here.is_empty()
    }
}

/// 頁尾裡標記按鈕的範圍：比頁尾文字那一行高，上下各留一點
#[must_use]
pub const fn button_row(footer: Rect, height: i32) -> Rect {
    let top = footer.bottom - height + quotient(height, 12);
    Rect::new(footer.left, top, footer.right, footer.bottom - quotient(height, 12))
}
