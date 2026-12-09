//! PDF：用 hayro（純 Rust）把一頁畫成灰階畫布，等比例放進指定大小。
//! 沒內嵌字型的中日文用閱讀器自己的字型代替；檔案內容以 `Arc` 共用，背景執行緒另外開一份來預先畫接下來可能看的頁（`prefetch`）。

pub mod outline;
pub mod prefetch;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_interpret::font::{FontData, FontQuery};
use hayro::hayro_interpret::hayro_cmap::CidFamily;
use hayro::hayro_interpret::util::TransformExt as _;
use hayro::hayro_syntax::{Pdf, PdfData};
use hayro::kurbo::Affine;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{RenderCache, RenderSettings, render_into};

use crate::base::numeric::{f32_from_i32, round};
use crate::render::graphics::Canvas;

/// 開好的 PDF；`clone_file` 給背景執行緒用
#[derive(Debug, Clone)]
pub struct PdfFile {
    data: PdfData,
    fallback_font: PathBuf,
}

/// 頁面放進 `width`×`height` 後的大小
#[must_use]
pub fn fitted((page_width, page_height): (f32, f32), (width, height): (i32, i32)) -> (i32, i32) {
    let scale = (f32_from_i32(width) / page_width.max(1.0)).min(f32_from_i32(height) / page_height.max(1.0));
    (round(page_width * scale).clamp(1, width.max(1)), round(page_height * scale).clamp(1, height.max(1)))
}

impl PdfFile {
    /// # Errors
    /// 讀不到或不是 PDF 時回傳原因
    pub fn open(path: &Path, fallback_font: &Path) -> Result<Self, String> {
        let data = fs::read(path).map_err(|error| format!("讀不到 {}：{error}", path.display()))?;
        let file = Self { data: PdfData::from(data), fallback_font: fallback_font.to_path_buf() };
        file.document()?;
        Ok(file)
    }

    /// # Errors
    /// 不是 PDF（或加密）時回傳原因
    pub fn document(&self) -> Result<Pdf, String> {
        Pdf::new(self.data.clone()).map_err(|error| format!("打不開這個 PDF：{error:?}"))
    }

    fn settings(&self) -> InterpreterSettings {
        let path = self.fallback_font.clone();
        let fallback = Arc::new(OnceLock::new());
        InterpreterSettings {
            font_resolver: Arc::new(move |query| match query {
                FontQuery::Standard(font) => Some(font.get_font_data()),
                FontQuery::Fallback(missing) => {
                    let cjk = missing.character_collection.as_ref().is_some_and(|collection| {
                        matches!(collection.family, CidFamily::AdobeCNS1 | CidFamily::AdobeGB1 | CidFamily::AdobeJapan1)
                    });
                    let own: Option<FontData> = if cjk {
                        fallback
                            .get_or_init(|| fs::read(&path).ok().map(|bytes| -> FontData { Arc::new(bytes) }))
                            .clone()
                    } else {
                        None
                    };
                    own.map(|data| (data, 0)).or_else(|| Some(missing.pick_standard_font().get_font_data()))
                }
            }),
            ..InterpreterSettings::default()
        }
    }

    /// 第 `index` 頁畫成剛好放進 `bounds`（寬、高）的灰階圖
    #[must_use]
    pub fn render(&self, pdf: &Pdf, index: usize, bounds: (i32, i32)) -> Option<Canvas> {
        let page = pdf.pages().get(index)?;
        let (width, height) = fitted(page.render_dimensions(), bounds);
        let (pixel_width, pixel_height) = (u16::try_from(width).ok()?, u16::try_from(height).ok()?);
        let (page_width, page_height) = page.render_dimensions();
        let transform = Affine::scale_non_uniform(
            f64::from(width) / f64::from(page_width.max(1.0)),
            f64::from(height) / f64::from(page_height.max(1.0)),
        ) * page.initial_transform(true).to_kurbo();
        let mut context = RenderContext::new(pixel_width, pixel_height);
        render_into(page, &RenderCache::new(), &self.settings(), &RenderSettings::default(), &mut context, transform);
        context.flush();
        let mut pixmap = Pixmap::new(pixel_width, pixel_height);
        let rasterizer = RasterizerSettings { target_init: TargetInit::Clear(WHITE), ..RasterizerSettings::default() };
        context.render_with(&mut pixmap, &mut Resources::default(), rasterizer);
        let pixels = pixmap
            .data()
            .iter()
            .map(|pixel| {
                let luma = u32::from(pixel.r) * 77 + u32::from(pixel.g) * 150 + u32::from(pixel.b) * 29;
                u8::try_from(luma >> 8).unwrap_or(u8::MAX)
            })
            .collect();
        Canvas::from_pixels(usize::from(pixel_width), usize::from(pixel_height), pixels)
    }
}

/// 測試用：產生一份 PDF，每頁畫一個黑色方塊（頁寬高 200×300 點）
#[cfg(test)]
#[must_use]
pub fn sample(pages: usize) -> Vec<u8> {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {pages} >>",
            (0..pages).map(|page| format!("{} 0 R", 3 + page * 2)).collect::<Vec<_>>().join(" ")
        ),
    ];
    for page in 0..pages {
        let content = format!("0 g {} 50 100 100 re f", 20 + page * 10);
        objects.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] /Contents {} 0 R >>", 4 + page * 2));
        objects.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
    }
    assemble(&objects)
}

/// 把物件（依序是 1 0 obj、2 0 obj…）組成 PDF；第一個是 catalog。給測試與模擬器的合成書用
#[must_use]
pub fn assemble(objects: &[String]) -> Vec<u8> {
    let mut output = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (number, body) in objects.iter().enumerate() {
        offsets.push(output.len());
        output.extend(format!("{} 0 obj\n{body}\nendobj\n", number + 1).as_bytes());
    }
    let xref = output.len();
    output.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        output.extend(format!("{offset:010} 00000 n \n").as_bytes());
    }
    output.extend(
        format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes(),
    );
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_render_to_fit_and_draw_their_content() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("講義.pdf");
        fs::write(&path, sample(2)).unwrap();
        let file = PdfFile::open(&path, Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
        let pdf = file.document().unwrap();
        assert_eq!(pdf.pages().len(), 2);
        let canvas = file.render(&pdf, 0, (400, 400)).unwrap();
        assert_eq!((canvas.width(), canvas.height()), (267, 400), "200×300 等比例放進 400×400");
        let dark = canvas.pixels().iter().filter(|pixel| **pixel < 64).count();
        assert!(dark > 5000, "方塊畫出來了：{dark}");
        assert!(file.render(&pdf, 5, (400, 400)).is_none());
        fs::write(&path, b"not a pdf").unwrap();
        assert!(PdfFile::open(&path, Path::new("x")).is_err());
    }
}
