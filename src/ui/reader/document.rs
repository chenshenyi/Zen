//! 閱讀畫面看書的方式：EPUB 與 PDF 各實作一份，畫面本身（翻頁、上下列、目錄）共用。

use std::fmt;

use crate::app::Context;
use crate::base::geometry::Rect;
use crate::data::library::Position;
use crate::render::graphics::Canvas;

/// 目錄的一項
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub title: String,
    pub depth: usize,
}

pub trait Document: fmt::Debug {
    /// 在 `frame` 裡畫目前這頁
    fn draw(&mut self, canvas: &mut Canvas, frame: Rect, context: &Context);
    /// 翻頁；已經在頭尾時回傳 false
    fn turn(&mut self, forward: bool, frame: Rect, context: &Context) -> bool;
    /// 目前這頁的起點
    fn position(&self) -> Position;
    /// `position` 在不在目前這頁
    fn shows(&self, position: Position, frame: Rect, context: &Context) -> bool;
    fn go_to(&mut self, position: Position, frame: Rect, context: &Context);
    /// 讀到全書的比例（0～1）
    fn fraction(&self) -> f32;
    /// 是不是最後一頁
    fn at_end(&self) -> bool;
    /// 頁尾的位置說明（例如「3／12」）
    fn location(&self) -> String;
    fn contents(&self) -> Vec<Entry>;
    /// 目前在目錄的哪一項
    fn current_entry(&self) -> Option<usize>;
    fn go_to_entry(&mut self, entry: usize, frame: Rect, context: &Context);
}
