//! 照演出清單接著讀：翻過這首的最後一頁接下一首的第一頁，往回翻過第一頁接上一首的最後一頁，只在同一個場次裡接（跨節照接）。
//! 開清單裡的曲子一律從第一頁開始。快到頭尾時先打開相鄰的那首（省電模式不做）。

use super::document::Document;
use super::{Reader, document_of, open_with};
use crate::app::{Command, Context, Screen};
use crate::ui::overlays::notice::Notice;

/// 離頭尾幾頁以內就先打開相鄰的曲子
const PREPARE_WITHIN: usize = 1;

#[derive(Debug)]
pub(super) struct Queue {
    /// 這個場次依曲序的書（識別碼）
    books: Vec<String>,
    at: usize,
    /// 先打開好的相鄰曲子：第幾首、停在最後一頁嗎、書
    prepared: Option<(usize, bool, Box<dyn Document>)>,
}

impl Queue {
    fn neighbour(&self, forward: bool) -> Option<usize> {
        let next = if forward { self.at.checked_add(1) } else { self.at.checked_sub(1) };
        next.filter(|next| *next < self.books.len())
    }
}

/// 打開清單裡第 `concert` 個場次的第 `index` 首（整場連續編號）
///
/// # Errors
/// 清單裡沒有這首或打不開時回傳原因
pub fn open_piece(concert: usize, index: usize, context: &Context) -> Result<Reader, String> {
    let found = context.library.setlist.concerts.get(concert).ok_or("清單裡沒有這個場次")?;
    let books: Vec<String> = found.pieces().map(|piece| piece.id.clone()).collect();
    let id = books.get(index).ok_or("清單裡沒有這首")?;
    let mut reader = open_with(id, context)?;
    reader.queue = Some(Queue { books, at: index, prepared: None });
    Ok(reader)
}

#[expect(clippy::multiple_inherent_impl, reason = "接著讀的方法放在這裡，mod.rs 才不會超過 400 行")]
impl Reader {
    /// 換到相鄰的曲子；沒有清單、已經在場次的頭尾時什麼都不做
    pub(super) fn cross(&mut self, forward: bool, context: &mut Context) -> Vec<Command> {
        if self.marking.is_some() {
            return Vec::new();
        }
        let Some(queue) = self.queue.as_mut() else { return Vec::new() };
        let Some(next) = queue.neighbour(forward) else { return Vec::new() };
        let prepared = queue.prepared.take().filter(|(at, last, _)| *at == next && *last != forward);
        let Some(id) = queue.books.get(next).cloned() else { return Vec::new() };
        // 先寫完這首的進度與筆跡：同一首排兩次時，重新打開要讀得到
        self.persist(context);
        let opened = open_with(&id, context);
        let mut opened = match opened {
            Ok(opened) => opened,
            Err(error) => return vec![Command::Push(Box::new(Notice::new("打不開下一首", &error)))],
        };
        let frame = self.frame_for(opened.document.full_bleed(), context);
        if let Some((_, _, document)) = prepared {
            opened.document = document;
        } else if !forward {
            opened.document.go_to_fraction(1.0, frame, context);
        }
        self.book = opened.book;
        self.title = opened.title;
        self.document = opened.document;
        self.progress = opened.progress;
        self.chrome = false;
        if let Some(current) = self.queue.as_mut() {
            current.at = next;
        }
        self.turned(context)
    }

    /// 先打開的相鄰曲子還在背景畫頁
    pub(super) fn queue_busy(&mut self) -> bool {
        let prepared = self.queue.as_mut().and_then(|queue| queue.prepared.as_mut());
        prepared.is_some_and(|(_, _, document)| document.busy())
    }

    /// 快到這首的頭尾時先打開相鄰的那首，停在會接到的那一頁
    pub(super) fn prepare_neighbour(&mut self, context: &Context) {
        if context.settings.power_saving {
            if let Some(queue) = self.queue.as_mut() {
                queue.prepared = None;
            }
            return;
        }
        let Some(queue) = self.queue.as_ref() else { return };
        let near = |forward: bool| {
            self.document.pages_left(forward).is_some_and(|left| left <= PREPARE_WITHIN)
                && queue.neighbour(forward).is_some()
        };
        let forward = if near(true) {
            true
        } else if near(false) {
            false
        } else {
            return;
        };
        let Some(next) = queue.neighbour(forward) else { return };
        if queue.prepared.as_ref().is_some_and(|(at, last, _)| *at == next && *last != forward) {
            return;
        }
        // 跟目前同一本時不先開：筆跡、進度還會再改
        let Some(id) = queue.books.get(next).filter(|id| **id != self.book.id) else { return };
        let Some(book) = context.library.book(id) else { return };
        let Ok(mut document) = document_of(book, context) else { return };
        let frame = self.frame_for(document.full_bleed(), context);
        if !forward {
            document.go_to_fraction(1.0, frame, context);
        }
        document.warm(frame, context);
        if let Some(current) = self.queue.as_mut() {
            current.prepared = Some((next, !forward, document));
        }
    }
}
