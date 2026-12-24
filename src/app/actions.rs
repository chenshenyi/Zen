//! App 自己處理的動作（轉向、前光、省電模式、存設定、離開）；其他動作交給最上層的畫面。

use super::{Action, App, Outcome, Platform, Refresh};
use crate::data::settings::View;

#[expect(clippy::multiple_inherent_impl, reason = "全域動作放在這裡，mod.rs 才不會超過 400 行")]
impl<P: Platform> App<P> {
    /// App 自己處理的動作；回傳要怎麼重畫，不是全域動作時回傳 None
    pub(super) fn global(&mut self, action: &Action) -> Option<Refresh> {
        match *action {
            Action::Rotate | Action::Flip => {
                let settings = &mut self.context.settings;
                let turn = if *action == Action::Flip { 2 } else { 1 };
                settings.rotation = (settings.rotation + turn) % 4;
                self.platform.rotate(settings.rotation);
                self.context.save_settings();
                Some(Refresh::Full)
            }
            Action::Light(light) => {
                self.context.settings.light = light;
                self.platform.set_light(light);
                Some(Refresh::Fast)
            }
            Action::TogglePowerSaving => {
                let settings = &mut self.context.settings;
                settings.power_saving = !settings.power_saving;
                self.context.save_settings();
                Some(Refresh::Partial)
            }
            Action::ToggleSetlist => {
                let settings = &mut self.context.settings;
                settings.view = if settings.view == View::Setlist { View::Library } else { View::Setlist };
                self.context.save_settings();
                Some(Refresh::Partial)
            }
            Action::SaveSettings => {
                self.context.save_settings();
                Some(Refresh::Partial)
            }
            Action::Exit => {
                self.finish(Outcome::Exit);
                Some(Refresh::Partial)
            }
            Action::Reboot => {
                self.finish(Outcome::Reboot);
                Some(Refresh::Partial)
            }
            Action::ShareUsb => {
                self.finish(Outcome::ShareUsb);
                Some(Refresh::Partial)
            }
            Action::Sort(_)
            | Action::ShowFilter
            | Action::Filter(_)
            | Action::ShowLight
            | Action::Open(_)
            | Action::OpenPiece(..)
            | Action::ShowContents
            | Action::GoToEntry(_)
            | Action::ShowBookmarks
            | Action::ShowJumps
            | Action::AddJump
            | Action::EditJump(_)
            | Action::GoToBookmark(_)
            | Action::ShowDisplay
            | Action::NameJump(_)
            | Action::RenameJump(_)
            | Action::DeleteJump(_) => None,
        }
    }
}
