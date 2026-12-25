//! 畫面：每個畫面自己畫、自己處理手勢，回傳要 App 做的事（`Command`）。

use std::fmt;

use super::Context;
use crate::base::geometry::Rect;
use crate::data::settings::{Filter, Light, Sort};
use crate::input::gesture::Gesture;
use crate::render::graphics::Canvas;

/// 電子紙的更新方式，由快到慢、由殘影多到少
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Refresh {
    /// 只有黑白、最快：手寫筆、按鈕回饋
    Fast,
    /// 灰階、不閃：一般畫面更新、翻頁
    Partial,
    /// 整個畫面閃一次清掉殘影
    Full,
}

/// 選單與對話框送出的動作；App 處理全域的，其他交給最上層的畫面（`Screen::act`）
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// 書庫：改排序、打開篩選畫面、套用篩選
    Sort(Sort),
    ShowFilter,
    Filter(Filter),
    /// 順時針轉 90 度；轉 180 度（上下顛倒）
    Rotate,
    Flip,
    ShowLight,
    Light(Light),
    /// 閱讀中：鎖住觸控與手寫筆
    LockTouch,
    SaveSettings,
    /// 打開書（識別碼）
    Open(String),
    /// 打開演出清單裡第幾個場次的第幾首
    OpenPiece(usize, usize),
    /// 書庫與演出清單兩種首頁互換
    ToggleSetlist,
    /// 閱讀中：打開目錄、跳到目錄第幾項、打開顯示調整
    ShowContents,
    GoToEntry(usize),
    /// 閱讀中：打開書籤清單、跳到第幾個書籤
    ShowBookmarks,
    GoToBookmark(usize),
    ShowDisplay,
    /// 跳轉標記：列出全部、新增（進入標記模式）、選了第幾個（改名或刪除）、取名（新增或改名中的那個）、改名第幾個、刪除第幾個
    ShowJumps,
    AddJump,
    EditJump(usize),
    NameJump(String),
    RenameJump(usize),
    DeleteJump(usize),
    Exit,
    Reboot,
    /// 連線到電腦（分享儲存空間）
    ShareUsb,
    /// 開關省電模式（`Settings::power_saving`）
    TogglePowerSaving,
}

pub enum Command {
    /// 打開新畫面（或疊上選單）
    Push(Box<dyn Screen>),
    /// 關掉最上層
    Pop,
    Act(Action),
    /// 重畫整個畫面，只把有變的部分送到螢幕
    Redraw(Refresh),
    /// 畫面已經直接畫在畫布上（手寫筆），只送這一塊
    Painted(Rect, Refresh),
}

impl fmt::Debug for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Push(screen) => f.debug_tuple("Push").field(screen).finish(),
            Self::Pop => f.write_str("Pop"),
            Self::Act(action) => f.debug_tuple("Act").field(action).finish(),
            Self::Redraw(refresh) => f.debug_tuple("Redraw").field(refresh).finish(),
            Self::Painted(rect, refresh) => f.debug_tuple("Painted").field(rect).field(refresh).finish(),
        }
    }
}

pub trait Screen: fmt::Debug {
    /// 畫整個畫面（疊加層只畫自己的部分）
    fn draw(&mut self, canvas: &mut Canvas, context: &Context);

    /// 處理手勢；`canvas` 是目前畫面的內容，手寫筆可以直接畫上去再回傳 `Painted`
    fn handle(&mut self, gesture: Gesture, context: &mut Context, canvas: &mut Canvas) -> Vec<Command>;

    /// 處理上層（選單）送來的動作
    fn act(&mut self, _action: Action, _context: &mut Context) -> Vec<Command> {
        Vec::new()
    }

    /// 畫面送到螢幕之後的空檔：預先準備接下來可能要用的東西
    fn idle(&mut self, _context: &Context) {}

    /// 背景還有工作在跑（淺睡會讓它停在一半）
    fn busy(&mut self) -> bool {
        false
    }

    /// 疊在前一個畫面上（選單、對話框）：前一個畫面照畫
    fn is_overlay(&self) -> bool {
        false
    }

    /// 能用手寫筆寫：筆一碰到螢幕就進入手寫模式（`App::input`）
    fn inks(&self) -> bool {
        false
    }

    /// 進入手寫模式之前：收起叫出的選單列（手寫模式不收觸控，收不起來）
    fn start_handwriting(&mut self) {}

    /// 有還沒寫進檔案的改動（閱讀進度、筆跡）。寫檔（暫存檔、fsync、rename）在 FAT 上慢，不在翻頁、抬筆時做；
    /// App 閒下來幾秒、休眠、離開、關掉這個畫面時呼叫 `persist`
    fn unsaved(&self) -> bool {
        false
    }

    /// 把還沒寫的改動寫進檔案
    fn persist(&mut self, _context: &mut Context) {}
}
