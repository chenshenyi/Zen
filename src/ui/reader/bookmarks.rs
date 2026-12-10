//! 書籤清單：書裡所有的書籤依位置排列，每項寫所在的章與位置（PDF 是頁碼與大綱），
//! 目前這頁的書籤左邊有黑條，點一項跳過去。從分頁列的「書籤」或其他清單右上角的書籤鍵打開。
//! 目錄、書籤、跳轉標記三個清單右上角都是同樣三個鍵（`list_buttons`）。

use super::Reader;
use super::contents::Contents;
use crate::app::{Action, Command, Context};
use crate::render::icons::Icon;

/// 目錄、書籤、跳轉標記三個清單右上角的鍵，依序；`selected` 是目前這個清單（0 目錄、1 書籤、2 跳轉標記）
pub(super) fn list_buttons(selected: usize) -> (Vec<(Icon, Action)>, Option<usize>) {
    let buttons = vec![
        (Icon::Contents, Action::ShowContents),
        (Icon::BookmarkFilled, Action::ShowBookmarks),
        (Icon::Jump, Action::ShowJumps),
    ];
    (buttons, Some(selected))
}

#[expect(clippy::multiple_inherent_impl, reason = "書籤清單的方法在這裡，mod.rs 才不會超過 400 行")]
impl Reader {
    pub(super) fn bookmark_list(&mut self, context: &Context) -> Command {
        let choices = self
            .progress
            .bookmarks
            .iter()
            .enumerate()
            .map(|(index, mark)| (self.document.describe(*mark), Action::GoToBookmark(index)))
            .collect();
        let list = Contents::choices("書籤", choices, self.bookmarked(context))
            .with_empty("還沒有書籤：點上方列的書籤圖示加入這頁")
            .with_buttons(list_buttons(1));
        Command::Push(Box::new(list))
    }
}
