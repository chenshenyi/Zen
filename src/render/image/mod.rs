//! 書裡的圖片：讀寬高（排版用，不解碼）與解碼成灰階畫布。支援 PNG、JPEG；有透明度的貼在白底上。

use std::io::Cursor;

use png::{ColorType, Decoder, Transformations};
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use crate::base::numeric::scale_byte;
use crate::render::graphics::Canvas;

/// 解碼的上限（像素邊長），擋掉損壞或過大的圖
const MAX_SIDE: usize = 8192;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

fn u16_be(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?)))
}

fn u32_be(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// 圖片的寬高，只讀檔頭
#[must_use]
pub fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.starts_with(PNG_SIGNATURE) {
        return Some((u32_be(bytes, 16)?, u32_be(bytes, 20)?));
    }
    if bytes.starts_with(&[0xFF, 0xD8]) {
        return jpeg_dimensions(bytes);
    }
    if bytes.starts_with(b"GIF8") {
        let little = |at: usize| Some(u32::from(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?)));
        return Some((little(6)?, little(8)?));
    }
    None
}

/// 走過 JPEG 的區段找 SOF（0xC0～0xCF，扣掉 C4、C8、CC）
fn jpeg_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    loop {
        while bytes.get(at) == Some(&0xFF) && bytes.get(at + 1) == Some(&0xFF) {
            at += 1;
        }
        if bytes.get(at) != Some(&0xFF) {
            return None;
        }
        let marker = *bytes.get(at + 1)?;
        let length = usize::try_from(u16_be(bytes, at + 2)?).ok()?;
        if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
            return Some((u16_be(bytes, at + 7)?, u16_be(bytes, at + 5)?));
        }
        at += 2 + length;
    }
}

/// 解碼成灰階；不支援的格式或損壞時回傳 None
#[must_use]
pub fn decode(bytes: &[u8]) -> Option<Canvas> {
    if bytes.starts_with(PNG_SIGNATURE) {
        decode_png(bytes)
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        decode_jpeg(bytes)
    } else {
        None
    }
}

fn decode_jpeg(bytes: &[u8]) -> Option<Canvas> {
    let options = DecoderOptions::default()
        .jpeg_set_out_colorspace(ColorSpace::Luma)
        .set_max_width(MAX_SIDE)
        .set_max_height(MAX_SIDE);
    let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), options);
    let pixels = decoder.decode().ok()?;
    let (width, height) = decoder.dimensions()?;
    Canvas::from_pixels(width, height, pixels)
}

/// 亮度（ITU-R BT.601 的整數近似）
fn luma(red: u8, green: u8, blue: u8) -> u8 {
    let sum = u32::from(red) * 77 + u32::from(green) * 150 + u32::from(blue) * 29;
    u8::try_from(sum >> 8).unwrap_or(u8::MAX)
}

/// 貼在白底上
fn over_white(gray: u8, alpha: u8) -> u8 {
    scale_byte(gray, alpha).saturating_add(u8::MAX - alpha)
}

fn decode_png(bytes: &[u8]) -> Option<Canvas> {
    let mut decoder = Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    let (width, height) = (usize::try_from(info.width).ok()?, usize::try_from(info.height).ok()?);
    if width > MAX_SIDE || height > MAX_SIDE {
        return None;
    }
    let data = buffer.get(..info.buffer_size())?;
    let pixels: Vec<u8> = match info.color_type {
        ColorType::Grayscale => data.to_vec(),
        ColorType::GrayscaleAlpha => {
            data.as_chunks::<2>().0.iter().map(|[gray, alpha]| over_white(*gray, *alpha)).collect()
        }
        ColorType::Rgb => data.as_chunks::<3>().0.iter().map(|[red, green, blue]| luma(*red, *green, *blue)).collect(),
        ColorType::Rgba => data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|[red, green, blue, alpha]| over_white(luma(*red, *green, *blue), *alpha))
            .collect(),
        ColorType::Indexed => return None,
    };
    Canvas::from_pixels(width, height, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32, color: ColorType, data: &[u8]) -> Vec<u8> {
        let mut output = Vec::new();
        let mut encoder = png::Encoder::new(&mut output, width, height);
        encoder.set_color(color);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().unwrap().write_image_data(data).unwrap();
        output
    }

    #[test]
    fn png_colors_become_gray_on_white() {
        let bytes = png(2, 1, ColorType::Rgba, &[255, 0, 0, 255, 0, 0, 0, 0]);
        assert_eq!(dimensions(&bytes), Some((2, 1)));
        let canvas = decode(&bytes).unwrap();
        assert_eq!(canvas.pixels()[0], luma(255, 0, 0));
        assert_eq!(canvas.pixels()[1], 255, "全透明是白的");
    }

    #[test]
    fn jpeg_size_is_read_from_the_frame_header() {
        // SOI、一個 APP0（長度 4）、SOF0：高 480、寬 640
        let bytes = [0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xC0, 0, 11, 8, 0x01, 0xE0, 0x02, 0x80, 1, 1, 0x11, 0];
        assert_eq!(dimensions(&bytes), Some((640, 480)));
        assert_eq!(dimensions(b"plain text"), None);
    }
}
