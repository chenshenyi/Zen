//! 斷行：整段排字一次，再依寬度切成行。中日韓字之間都能斷，西文只在空白斷；
//! 避頭（行首不放「，。」）、避尾（行尾不放「（「」）；一個避頭標點可以懸在行尾外面，不把前一個字擠下去。
//! 除了段落最後一行，其餘行把多出來的寬度平均分給字距（左右對齊）。

use crate::base::numeric::{f32_from_usize, multiply_add};
use crate::render::text::{Font, Placed};

/// 不能放在行首
const NO_START: &str = "、。，．：；！？）」』】〕〉》’”…‥ー々ゝゞヽヾ・,.:;!?)]}%";
/// 不能放在行尾
const NO_END: &str = "（「『【〔〈《‘“([{";
/// 剩下的寬度超過行寬的這個比例就不左右對齊（西文長字斷不開時，硬拉開很難看）
const JUSTIFY_LIMIT: f32 = 0.25;

#[must_use]
pub fn is_cjk(character: char) -> bool {
    matches!(u32::from(character), 0x2E80..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

/// 排好的一行：字形的 x 從行首算起
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub glyphs: Vec<Placed>,
    /// 這行第一個字在段落裡是第幾個字元
    pub start: u32,
    pub width: f32,
}

/// 一個字群（同一個 cluster 的字形）：在 `placed` 裡的範圍與對應的字元
#[derive(Debug, Clone, Copy)]
struct Unit {
    first: usize,
    end: usize,
    character: char,
    char_index: u32,
    x: f32,
    right: f32,
}

fn units(text: &str, placed: &[Placed]) -> Vec<Unit> {
    let offsets: Vec<(usize, char)> = text.char_indices().collect();
    let char_at = |byte: usize| -> (u32, char) {
        let index = offsets.partition_point(|(offset, _)| *offset <= byte).saturating_sub(1);
        let character = offsets.get(index).map_or(' ', |(_, character)| *character);
        (u32::try_from(index).unwrap_or(u32::MAX), character)
    };
    let mut result: Vec<Unit> = Vec::new();
    for (position, glyph) in placed.iter().enumerate() {
        let right = glyph.x + glyph.advance;
        match result.last_mut() {
            Some(unit) if placed.get(unit.first).is_some_and(|first| first.cluster == glyph.cluster) => {
                unit.end = position + 1;
                unit.right = unit.right.max(right);
            }
            _ => {
                let (char_index, character) = char_at(glyph.cluster);
                result.push(Unit { first: position, end: position + 1, character, char_index, x: glyph.x, right });
            }
        }
    }
    result
}

fn can_break(before: Unit, after: Unit) -> bool {
    if NO_START.contains(after.character) || NO_END.contains(before.character) {
        return false;
    }
    before.character.is_whitespace() || is_cjk(before.character) || is_cjk(after.character)
}

/// 把 `text`（不含換行）排成寬 `width` 的行；第一行縮排 `indent`
#[must_use]
pub fn break_lines(font: &Font, text: &str, size: f32, width: f32, indent: f32) -> Vec<Line> {
    break_placed(text, &font.shape(text, size), width, indent)
}

/// 把排好的字（`x` 是沿著行的位置，橫排或直排都可以）切成長 `width` 的行；第一行縮排 `indent`
#[must_use]
pub fn break_placed(text: &str, placed: &[Placed], width: f32, indent: f32) -> Vec<Line> {
    let units = units(text, placed);
    let mut lines = Vec::new();
    let mut start = 0;
    while start < units.len() {
        let available = if lines.is_empty() { width - indent } else { width };
        let origin = units.get(start).map_or(0.0, |unit| unit.x);
        let mut end = start;
        while units.get(end).is_some_and(|unit| unit.right - origin <= available + 0.01) {
            end += 1;
        }
        if end < units.len() {
            end = choose_break(&units, start, end);
        }
        let last = end >= units.len();
        lines.push(make_line(placed, &units, (start, end), available, last));
        start = end;
        while units.get(start).is_some_and(|unit| unit.character == ' ') {
            start += 1;
        }
    }
    lines
}

/// `end` 是第一個放不下的字群；回傳這行實際的結尾
fn choose_break(units: &[Unit], start: usize, end: usize) -> usize {
    let (Some(overflow), Some(previous)) = (units.get(end), end.checked_sub(1).and_then(|at| units.get(at))) else {
        return end.max(start + 1);
    };
    let next_too = units.get(end + 1).is_some_and(|next| NO_START.contains(next.character));
    if end > start && NO_START.contains(overflow.character) && !NO_START.contains(previous.character) && !next_too {
        // 懸掛：標點留在這行（只懸一個；「？」」連著兩個時往前找斷點，把前一個字一起帶下去）
        return end + 1;
    }
    if end > start && can_break(*previous, *overflow) {
        return end;
    }
    (start + 1..end)
        .rev()
        .find(|at| match (units.get(at - 1), units.get(*at)) {
            (Some(before), Some(after)) => can_break(*before, *after),
            _ => false,
        })
        .unwrap_or_else(|| end.max(start + 1))
}

fn make_line(placed: &[Placed], units: &[Unit], (start, end): (usize, usize), available: f32, last: bool) -> Line {
    let mut visible_end = end;
    while visible_end > start && units.get(visible_end - 1).is_some_and(|unit| unit.character == ' ') {
        visible_end -= 1;
    }
    let first = units.get(start).map_or(0, |unit| unit.first);
    let glyph_end =
        units.get(visible_end.saturating_sub(1)).filter(|_| visible_end > start).map_or(first, |unit| unit.end);
    let origin = units.get(start).map_or(0.0, |unit| unit.x);
    let width = units
        .get(visible_end.saturating_sub(1))
        .filter(|_| visible_end > start)
        .map_or(0.0, |unit| unit.right - origin);
    // 多出來的寬度只分給能斷行的地方（中日文字之間、西文的空白），西文字母之間不拉開
    let stretchable = |at: usize| match (units.get(at - 1), units.get(at)) {
        (Some(before), Some(after)) => can_break(*before, *after),
        _ => false,
    };
    let gaps = (start + 1..visible_end).filter(|at| stretchable(*at)).count();
    let extra = available - width;
    let spacing = if !last && gaps > 0 && extra > 0.0 && extra < available * JUSTIFY_LIMIT {
        extra / f32_from_usize(gaps)
    } else {
        0.0
    };
    let mut glyphs = Vec::with_capacity(glyph_end.saturating_sub(first));
    let mut stretched = 0_usize;
    for at in start..visible_end {
        if at > start && stretchable(at) {
            stretched += 1;
        }
        let shift = multiply_add(spacing, f32_from_usize(stretched), -origin);
        let Some(unit) = units.get(at) else { break };
        for glyph in placed.get(unit.first..unit.end).unwrap_or_default() {
            glyphs.push(Placed { x: glyph.x + shift, ..*glyph });
        }
    }
    let width = if spacing > 0.0 { available } else { width };
    Line { glyphs, start: units.get(start).map_or(0, |unit| unit.char_index), width }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::LazyLock;

    use super::*;

    static FONT: LazyLock<Font> = LazyLock::new(|| Font::load(Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap());

    fn line_texts(text: &str, columns: f32) -> Vec<String> {
        let size = 40.0;
        let chars: Vec<char> = text.chars().collect();
        let lines = break_lines(&FONT, text, size, size * columns, 0.0);
        let starts: Vec<usize> =
            lines.iter().map(|line| usize::try_from(line.start).unwrap()).chain([chars.len()]).collect();
        starts.windows(2).map(|pair| chars[pair[0]..pair[1]].iter().collect::<String>().trim_end().to_owned()).collect()
    }

    #[test]
    fn chinese_breaks_anywhere_and_lines_are_justified() {
        let lines = line_texts("一二三四五六七八九十甲乙丙", 5.0);
        assert_eq!(lines, ["一二三四五", "六七八九十", "甲乙丙"]);
        let laid = break_lines(&FONT, "一二三四五六七", 40.0, 205.0, 0.0);
        assert!((laid[0].width - 205.0).abs() < 0.01, "非最後一行撐滿：{}", laid[0].width);
        assert!(laid[1].width < 205.0, "最後一行不撐");
    }

    #[test]
    fn closing_punctuation_hangs_and_opening_marks_move_down() {
        assert_eq!(line_texts("一二三四五。六七", 5.0), ["一二三四五。", "六七"], "句號懸在行尾");
        assert_eq!(line_texts("一二三四「五六」", 5.0), ["一二三四", "「五六」"], "「不留在行尾");
        assert_eq!(
            line_texts("一二三四五？」六七", 5.0),
            ["一二三四", "五？」六七"],
            "兩個避頭標點不懸，帶前一個字下去"
        );
    }

    #[test]
    fn latin_lines_stretch_only_between_words() {
        let width = FONT.width("alpha beta gamma", 40.0) + 30.0;
        let laid = break_lines(&FONT, "alpha beta gamma delta epsilon", 40.0, width, 0.0);
        let first = &laid[0];
        assert!((first.width - width).abs() < 0.01, "撐滿：{} / {width}", first.width);
        let shaped = FONT.shape("alpha", 40.0);
        let natural = shaped[1].x - shaped[0].x;
        assert!((first.glyphs[1].x - first.glyphs[0].x - natural).abs() < 0.01, "同一個字的字母間距不變");
    }

    #[test]
    fn latin_words_break_at_spaces_and_indent_shortens_the_first_line() {
        let lines = line_texts("hello wonderful world", 6.0);
        assert!(lines.iter().all(|line| !line.starts_with(' ')), "{lines:?}");
        assert!(lines.contains(&"world".to_owned()), "{lines:?}");
        let indented = break_lines(&FONT, "一二三四五六", 40.0, 200.0, 80.0);
        assert_eq!(indented[1].start, 3, "第一行縮兩字只放三個字");
    }
}
