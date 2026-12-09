//! 書籤清單：書裡所有的書籤依位置排列，每項寫所在的章與位置（PDF 是頁碼與大綱），
//! 目前這頁的書籤左邊有黑條，點一項跳過去。從分頁列的「書籤」或目錄上方的書籤鍵打開；上方另有跳轉標記清單的鍵。

use super::Reader;
use super::contents::Contents;
use crate::app::{Action, Command, Context};
use crate::render::icons::Icon;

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
            .with_buttons(vec![(Icon::Jump, Action::ShowJumps), (Icon::Contents, Action::ShowContents)]);
        Command::Push(Box::new(list))
    }
}
