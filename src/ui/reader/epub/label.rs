//! 書籤清單上一個位置的說明：所在的章與讀到全書的比例。

use super::EpubDocument;
use crate::base::numeric::{f32_from_u64, multiply_add, round};
use crate::data::library::Position;

impl EpubDocument {
    /// 所在的章（目錄裡最後一個不在它之後的項目）與讀到全書的比例；要讀那一段的文字（不排版）才知道錨點與段內的位置
    pub(super) fn label(&mut self, position: Position) -> String {
        let Position::Text { chapter, offset } = position else { return String::new() };
        let chapter = usize::try_from(chapter).unwrap_or(0);
        let section = self.section_of(chapter);
        if section < self.sections.len() {
            let _loaded = self.joined(section);
        }
        let before = self.before.get(section).copied().unwrap_or(0);
        let weight = self.before.get(section + 1).copied().unwrap_or(self.total).saturating_sub(before);
        let within = self.contents.get(&section).map_or(0.0, |joined| {
            let start = joined.starts.get(chapter.saturating_sub(self.sections.get(section).copied().unwrap_or(0)));
            let at = start.copied().unwrap_or(0).saturating_add(offset);
            (f32_from_u64(u64::from(at)) / f32_from_u64(u64::from(joined.content.length.max(1)))).min(1.0)
        });
        let fraction =
            multiply_add(f32_from_u64(weight), within, f32_from_u64(before)) / f32_from_u64(self.total.max(1));
        let percent = format!("{}%", round((fraction * 100.0).clamp(0.0, 100.0).floor()));
        // 同一個檔裡指到錨點的項目：比錨點與書籤在段內的位置
        let joined = self.contents.get(&section);
        let first = self.sections.get(section).copied().unwrap_or(0);
        let start_of = |file: usize| joined.and_then(|joined| joined.starts.get(file.checked_sub(first)?)).copied();
        let title = self.epub.toc.iter().rev().find(|entry| {
            let Some(file) = self.epub.chapter_of(&entry.path) else { return false };
            if file != chapter || entry.anchor.is_none() {
                return file <= chapter;
            }
            let anchor = entry.anchor.as_ref().and_then(|anchor| joined?.content.anchors.get(anchor)).copied();
            anchor.zip(start_of(chapter)).is_some_and(|(anchor, start)| anchor <= start.saturating_add(offset))
        });
        title.map_or_else(|| percent.clone(), |entry| format!("{}　{percent}", entry.title))
    }
}
