//! 背景畫頁：一條執行緒自己開一份 PDF（整本只解析一次），照優先順序畫要的頁，畫好一頁就送回一頁。
//! 新的清單取代還沒畫的舊清單；正在畫的那頁畫完照樣送回。擁有者丟掉 `Prefetcher` 時執行緒自己結束。

use std::collections::VecDeque;
use std::sync::atomic::AtomicU32;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;

use super::PdfFile;
use crate::base::timing::Laps;
use crate::render::graphics::Canvas;

/// 第幾頁（從 0 開始）、放進多大的範圍
pub type Request = (usize, (i32, i32));

static RENDERS: AtomicU32 = AtomicU32::new(0);

#[derive(Debug)]
pub struct Prefetcher {
    requests: Sender<Vec<Request>>,
    results: Receiver<(Request, Option<Canvas>)>,
    /// 最近一次送出的清單（收到的會拿掉）
    waiting: Vec<Request>,
}

impl Prefetcher {
    #[must_use]
    pub fn start(file: PdfFile) -> Self {
        let (requests, inbox) = mpsc::channel();
        let (outbox, results) = mpsc::channel();
        thread::spawn(move || work(&file, &inbox, &outbox));
        Self { requests, results, waiting: Vec::new() }
    }

    /// 改成畫這些頁（依優先順序）；跟還沒收到的一樣就不重送
    pub fn request(&mut self, pages: Vec<Request>) {
        if pages == self.waiting {
            return;
        }
        if self.requests.send(pages.clone()).is_ok() {
            self.waiting = pages;
        }
    }

    /// 收畫好的頁；`wanted` 是現在就要的那頁：已經排了就提到最前面、等它畫完
    pub fn collect(&mut self, wanted: Option<Request>) -> Vec<(Request, Canvas)> {
        let mut done = Vec::new();
        loop {
            match self.results.try_recv() {
                Ok(result) => self.receive(result, &mut done),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return done,
            }
        }
        let Some(wanted) = wanted.filter(|wanted| self.waiting.contains(wanted)) else { return done };
        if self.waiting.first() != Some(&wanted) {
            self.request(vec![wanted]);
        }
        while self.waiting.contains(&wanted) {
            let Ok(result) = self.results.recv() else { break };
            self.receive(result, &mut done);
        }
        done
    }

    fn receive(&mut self, (request, canvas): (Request, Option<Canvas>), done: &mut Vec<(Request, Canvas)>) {
        self.waiting.retain(|waiting| *waiting != request);
        if let Some(canvas) = canvas {
            done.push((request, canvas));
        }
    }
}

fn work(file: &PdfFile, inbox: &Receiver<Vec<Request>>, outbox: &Sender<(Request, Option<Canvas>)>) {
    let pdf = file.document().ok();
    let mut queue = VecDeque::new();
    loop {
        // 沒事做就等新清單；有事做時先看有沒有更新的清單
        let mut newest = if queue.is_empty() {
            let Ok(list) = inbox.recv() else { return };
            Some(list)
        } else {
            None
        };
        loop {
            match inbox.try_recv() {
                Ok(list) => newest = Some(list),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        if let Some(list) = newest {
            queue = VecDeque::from(list);
        }
        let Some((page, bounds)) = queue.pop_front() else { continue };
        let laps = Laps::start();
        let canvas = pdf.as_ref().and_then(|pdf| file.render(pdf, page, bounds));
        laps.report(&RENDERS, format_args!("背景畫 PDF 第 {} 頁", page + 1));
        if outbox.send(((page, bounds), canvas)).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;
    use crate::document::pdf::sample;

    #[test]
    fn requested_pages_come_back_and_a_wanted_page_is_waited_for() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("講義.pdf");
        fs::write(&path, sample(3)).unwrap();
        let file = PdfFile::open(&path, Path::new("assets/fonts/Iansui-Regular.ttf")).unwrap();
        let mut prefetcher = Prefetcher::start(file);
        let size = (400, 400);
        prefetcher.request(vec![(1, size), (2, size), (9, size)]);
        // 要第 3 頁：提到最前面並等它畫完
        let mut done: Vec<usize> = prefetcher.collect(Some((2, size))).iter().map(|((page, _), _)| *page).collect();
        assert!(done.contains(&2), "{done:?}");
        // 不存在的頁送回「畫不出來」，不會一直等
        prefetcher.request(vec![(9, size)]);
        assert!(prefetcher.collect(Some((9, size))).iter().all(|((page, _), _)| *page != 9));
        assert_eq!(prefetcher.waiting, Vec::new());
        // 沒排過的頁不等（呼叫的人自己畫）
        done.extend(prefetcher.collect(Some((0, size))).iter().map(|((page, _), _)| *page));
        assert!(!done.contains(&0), "{done:?}");
    }
}
