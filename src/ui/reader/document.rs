//! 閱讀畫面看書的方式：EPUB 與 PDF 各實作一份，畫面本身（翻頁、上下列、目錄）共用。

use std::fmt;

use crate::app::Context;
use crate::base::geometry::{Point, Rect};
use crate::data::library::Position;
use crate::input::Phase;
use crate::render::graphics::Canvas;

/// 目錄的一項
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub title: String,
    pub depth: usize,
}

/// 手寫筆的一個事件；`erase` 是按著筆身的橡皮擦鍵
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pen {
    pub phase: Phase,
    pub point: Point,
    pub erase: bool,
}

/// 手寫筆處理完的結果
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inked {
    Nothing,
    /// 已直接畫在畫布上的範圍
    Painted(Rect),
    /// 擦掉了筆畫，要整頁重畫
    Erased,
    /// 抬筆：這一筆的範圍用灰階重畫一次（快速模式只有黑白，筆畫邊緣與底下的頁面要補回灰階）
    Finished(Rect),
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
    /// 跳到全書的這個比例（進度條）
    fn go_to_fraction(&mut self, fraction: f32, frame: Rect, context: &Context);
    /// 是不是最後一頁
    fn at_end(&self) -> bool;
    /// 頁尾的位置說明（例如「3／12」）
    fn location(&self) -> String;
    fn contents(&self) -> Vec<Entry>;
    /// 書籤清單上這個位置的說明（所在的章與位置）
    fn describe(&mut self, position: Position) -> String;
    /// 目前在目錄的哪一項
    fn current_entry(&self) -> Option<usize>;
    fn go_to_entry(&mut self, entry: usize, frame: Rect, context: &Context);

    /// 畫面送出後的空檔：預先準備翻頁可能用到的東西；`targets` 是這頁跳轉標記要去的位置
    fn prepare(&mut self, _frame: Rect, _context: &Context, _targets: &[Position]) {}

    /// 背景還在畫頁
    fn busy(&mut self) -> bool {
        false
    }

    /// 頁面要不要佔滿整個螢幕（PDF 本身有留白，不再加邊界）
    fn full_bleed(&self) -> bool {
        false
    }

    /// 到這本書的尾（`forward`）或頭還有幾頁；還很遠、算不出來時是 None
    fn pages_left(&self, forward: bool) -> Option<usize>;

    /// 先準備好目前這頁（演出清單先打開的下一首）
    fn warm(&mut self, _frame: Rect, _context: &Context) {}

    /// 目前這頁只有文字與線條，改成黑白不會少掉內容
    fn monochrome(&self) -> bool {
        false
    }

    /// 能不能用手寫筆寫（筆一碰就進入手寫模式）
    /// 有還沒寫進檔案的筆跡
    fn unsaved(&self) -> bool {
        false
    }

    /// 把筆跡寫進檔案
    fn persist(&mut self) {}

    fn inks(&self) -> bool {
        false
    }

    /// 手寫筆；不支援的格式什麼都不做
    fn pen(&mut self, _pen: Pen, _canvas: &mut Canvas, _context: &Context) -> Inked {
        Inked::Nothing
    }
}
