//! 連線到電腦時停在螢幕上的那一頁。連線只從書庫選單的「連線到電腦」進入（Zen 不偵測 USB 線，閒著時不必醒來看）：
//! Zen 結束，由啟動腳本卸載儲存空間、交給電腦；拔線或在電腦上退出後再開 Zen（`docs/hardware.md`「連線到電腦」）。

use crate::app::Context;
use crate::base::geometry::Rect;
use crate::base::numeric::quotient;
use crate::render::graphics::Canvas;
use crate::ui::theme::{BAR_HEIGHT, BLACK, GRAY, SMALL_SIZE, TITLE_SIZE};
use crate::ui::widgets::text::{Align, label};

const NAME_SIZE: f32 = 96.0;

/// 連線中的畫面：Zen 結束後電子紙一直停在這一頁，直到拔線或電腦退出、Zen 重新開起來
pub fn connected(canvas: &mut Canvas, context: &Context) {
    let screen = canvas.rect();
    let center = screen.center();
    let name = Rect::new(screen.left, center.y - BAR_HEIGHT * 2, screen.right, center.y - quotient(BAR_HEIGHT, 2));
    label(canvas, &context.font, "Zen", name, (NAME_SIZE, BLACK, Align::Center));
    let title = Rect::new(screen.left, center.y, screen.right, center.y + BAR_HEIGHT);
    label(canvas, &context.font, "已連線到電腦", title, (TITLE_SIZE, BLACK, Align::Center));
    let hint = Rect::new(screen.left, center.y + BAR_HEIGHT, screen.right, center.y + BAR_HEIGHT * 2);
    let text = "在電腦上退出 Kobo 或拔掉線後回到 Zen";
    label(canvas, &context.font, text, hint, (SMALL_SIZE, GRAY, Align::Center));
}
