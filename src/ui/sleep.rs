//! 休眠畫面：休眠時電子紙停在最後送出的內容，所以先換成這一頁，不讓時鐘、電量停在舊的值。
//! 有螢幕保護圖（`<資料>/screensaver/` 裡的 PNG、JPEG，由 Zen Management 放進去）時每次挑一張、等比例放進整個畫面；
//! 沒有、或讀不了時畫「Zen 休眠中」。睡太久自動關機時換成「已關機」（`powered_off`）。

use std::fs;
use std::path::{Path, PathBuf};

use crate::app::Context;
use crate::base::geometry::Rect;
use crate::base::log::warn;
use crate::base::numeric::{quotient, signed};
use crate::render::graphics::Canvas;
use crate::render::image;
use crate::ui::theme::{BAR_HEIGHT, BLACK, GRAY, SMALL_SIZE};
use crate::ui::widgets::text::{Align, label};

const NAME_SIZE: f32 = 96.0;

fn is_picture(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    // `._` 開頭的是 macOS 在 FAT 上留下的資源檔
    !name.starts_with('.') && [".png", ".jpg", ".jpeg"].iter().any(|suffix| name.ends_with(suffix))
}

/// 螢幕保護圖，依檔名排序；資料夾不在時是空的
#[must_use]
pub fn pictures(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)
        .map_or_default(|entries| entries.filter_map(|entry| entry.ok().map(|entry| entry.path())).collect());
    files.retain(|path| is_picture(path));
    files.sort();
    files
}

/// 依時間挑一張（每次休眠大多不同），解碼成灰階
fn picture(context: &Context) -> Option<Canvas> {
    let files = pictures(&context.paths.screensaver());
    let count = u64::try_from(files.len()).ok().filter(|count| *count > 0)?;
    let path = files.get(usize::try_from(context.now % count).ok()?)?;
    let decoded = fs::read(path).ok().and_then(|bytes| image::decode(&bytes));
    if decoded.is_none() {
        warn(&format!("螢幕保護圖讀不了：{}", path.display()));
    }
    decoded
}

/// 等比例放進 `screen` 的最大矩形，置中
#[must_use]
pub fn fit(size: (i32, i32), screen: Rect) -> Rect {
    let (width, height) = size;
    let (screen_width, screen_height) = (screen.width(), screen.height());
    if width <= 0 || height <= 0 {
        return screen;
    }
    let (fitted_width, fitted_height) =
        if i64::from(width) * i64::from(screen_height) <= i64::from(height) * i64::from(screen_width) {
            (quotient(width.saturating_mul(screen_height), height), screen_height)
        } else {
            (screen_width, quotient(height.saturating_mul(screen_width), width))
        };
    let center = screen.center();
    Rect::sized(
        center.x - quotient(fitted_width, 2),
        center.y - quotient(fitted_height, 2),
        fitted_width,
        fitted_height,
    )
}

pub fn draw(canvas: &mut Canvas, context: &Context) {
    let screen = canvas.rect();
    if let Some(picture) = picture(context) {
        let target = fit((signed(picture.width()), signed(picture.height())), screen);
        canvas.draw_scaled(&picture, target);
        return;
    }
    name_and_hint(canvas, context, "休眠中・按電源鍵喚醒");
}

/// 睡太久自動關機後停在螢幕上的頁
pub fn powered_off(canvas: &mut Canvas, context: &Context) {
    name_and_hint(canvas, context, "已關機・按住電源鍵開機");
}

/// 畫面中間大大的「Zen」，底下一行灰色的說明
fn name_and_hint(canvas: &mut Canvas, context: &Context, hint: &str) {
    let screen = canvas.rect();
    let center = screen.center();
    let name = Rect::new(screen.left, center.y - BAR_HEIGHT * 2, screen.right, center.y - quotient(BAR_HEIGHT, 2));
    label(canvas, &context.font, "Zen", name, (NAME_SIZE, BLACK, Align::Center));
    let below = Rect::new(screen.left, center.y, screen.right, center.y + BAR_HEIGHT);
    label(canvas, &context.font, hint, below, (SMALL_SIZE, GRAY, Align::Center));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_fit_inside_the_screen_and_skip_other_files() {
        let screen = Rect::sized(0, 0, 1440, 1920);
        assert_eq!(fit((1440, 1920), screen), screen);
        assert_eq!(fit((1000, 500), screen), Rect::sized(0, 600, 1440, 720), "橫的圖上下留白");
        assert_eq!(fit((500, 2000), screen), Rect::sized(480, 0, 480, 1920), "細長的圖左右留白");
        let folder = tempfile::tempdir().unwrap();
        for name in ["b.png", "a.JPG", "._a.JPG", "notes.txt"] {
            fs::write(folder.path().join(name), b"").unwrap();
        }
        let names: Vec<String> = pictures(folder.path())
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["a.JPG", "b.png"]);
        assert_eq!(pictures(&folder.path().join("沒有")), Vec::<PathBuf>::new());
    }
}
