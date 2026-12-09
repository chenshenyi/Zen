//! App：畫面堆疊、手勢分派、重畫與送到螢幕。
//! 每次重畫都畫整個畫面，再跟螢幕上的內容比對，只送有變的矩形，電子紙更新得快、閃得少。

pub mod context;
pub mod platform;
pub mod screen;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::sync::atomic::AtomicU32;

pub use context::Context;
pub use platform::{Platform, Status};
pub use screen::{Action, Command, Refresh, Screen};

use crate::base::geometry::Rect;
use crate::base::timing::Laps;
use crate::input::gesture::{Gesture, Recognizer};
use crate::input::{Button, Input, Phase, Seconds};
use crate::render::graphics::Canvas;

/// App 結束的方式
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// 回到 Kobo 原本的系統
    Exit,
    Reboot,
    /// 把儲存空間分享給電腦（啟動腳本做，拔線或電腦退出後再開 Zen）
    ShareUsb,
}

/// 電源鍵按住超過這麼久（秒）才放開：離開 Zen、回到 Kobo 原本的系統（不靠觸控也能離開）
pub const EXIT_HOLD: Seconds = 3.0;

/// 點擊、滑動與翻頁鍵之間至少隔這麼久（秒）；更快的丟掉，不排隊
pub const TAP_INTERVAL: Seconds = 0.25;

/// 手寫筆最後一次碰到螢幕後這麼久（秒）內的觸控丟掉：寫字時手掌壓在螢幕上不會翻頁、叫出選單
pub const PALM_GUARD: Seconds = 0.6;
/// 換分鐘後多等多久才醒來（秒），確保醒來時時鐘已經換了
const MINUTE_MARGIN: Seconds = 0.5;
/// 翻頁、寫字之後停手多久才寫檔（秒）
const PERSIST_AFTER: Seconds = 5.0;
/// 兩次醒來至少隔多久（秒）
const MIN_WAKE: Seconds = 1.0;

/// 直接畫在畫布上的整頁（休眠畫面）
pub type Painter = fn(&mut Canvas, &Context);

/// 接上電腦時疊上的詢問（`Screen::closes_on_unplug` 是 true）
pub type Prompt = fn() -> Box<dyn Screen>;

#[derive(Debug)]
pub struct App<P: Platform> {
    platform: P,
    context: Context,
    stack: Vec<Box<dyn Screen>>,
    /// 畫面畫出來的內容
    canvas: Canvas,
    /// 螢幕上現在的內容
    shown: Canvas,
    recognizer: Recognizer,
    outcome: Option<Outcome>,
    /// 休眠前畫的頁；沒有就讓螢幕停在目前的內容
    sleep_screen: Option<Painter>,
    /// 電源鍵按下的時間
    power_since: Option<Seconds>,
    /// 上一次接受的點擊、滑動或翻頁鍵的時間
    last_tap: Option<Seconds>,
    /// 上一次處理完的時間：在這之前發生的點擊是忙的時候進來的，丟掉
    ready_at: Seconds,
    /// 一批輸入處理中：畫好的區域先合併，整批處理完才送一次（`inputs`）
    batching: bool,
    deferred: Option<(Rect, Refresh)>,
    /// 這個時間以前的觸控丟掉（手寫筆剛用過）
    palm_until: Seconds,
    /// 接上電腦時問要不要連線；沒有就不問
    usb_prompt: Option<Prompt>,
    /// 上一次有輸入的時間（自動休眠從這裡算）
    last_input: Seconds,
}

/// 要限制間隔的手勢：點擊、長按、滑動、翻頁鍵放開（畫面在放開時翻頁；手寫筆、橡皮擦不限）
const fn throttled(gesture: &Gesture) -> bool {
    match *gesture {
        Gesture::Tap(_) | Gesture::Hold(_) | Gesture::Swipe { .. } => true,
        Gesture::Button { button: Button::Forward | Button::Backward, pressed } => !pressed,
        Gesture::Button { .. } | Gesture::Pen { .. } | Gesture::Orientation(_) => false,
    }
}

impl<P: Platform> App<P> {
    pub fn new(mut platform: P, context: Context, root: Box<dyn Screen>) -> Self {
        platform.rotate(context.settings.rotation);
        platform.set_light(context.settings.light);
        let (width, height) = platform.size();
        let mut app = Self {
            platform,
            context,
            stack: vec![root],
            canvas: Canvas::new(width, height, u8::MAX),
            shown: Canvas::default(),
            recognizer: Recognizer::default(),
            outcome: None,
            sleep_screen: None,
            power_since: None,
            last_tap: None,
            ready_at: Seconds::NEG_INFINITY,
            batching: false,
            deferred: None,
            palm_until: Seconds::NEG_INFINITY,
            usb_prompt: None,
            last_input: Seconds::NEG_INFINITY,
        };
        app.last_input = app.platform.now();
        app.redraw(Refresh::Full);
        app
    }

    /// 休眠前先畫 `painter` 這一頁、整頁重刷
    #[must_use]
    pub const fn with_sleep_screen(mut self, painter: Painter) -> Self {
        self.sleep_screen = Some(painter);
        self
    }

    /// 接上電腦時疊上 `prompt` 問要不要連線
    #[must_use]
    pub const fn with_usb_prompt(mut self, prompt: Prompt) -> Self {
        self.usb_prompt = Some(prompt);
        self
    }

    #[must_use]
    pub const fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    #[must_use]
    pub const fn platform(&self) -> &P {
        &self.platform
    }

    pub const fn platform_mut(&mut self) -> &mut P {
        &mut self.platform
    }

    #[must_use]
    pub const fn context(&self) -> &Context {
        &self.context
    }

    /// 送進一批原始輸入事件：畫好的區域（筆跡）合併成一次螢幕更新，筆寫得快時不會塞住
    pub fn inputs(&mut self, inputs: impl IntoIterator<Item = Input>) {
        self.batching = true;
        for input in inputs {
            self.input(input);
            if self.outcome.is_some() {
                break;
            }
        }
        self.batching = false;
        if let Some((rect, mode)) = self.deferred.take() {
            self.platform.present(&self.canvas, rect, mode);
            self.shown.copy_rect(&self.canvas, rect);
        }
    }

    /// 送進一個原始輸入事件
    pub fn input(&mut self, input: Input) {
        self.last_input = self.platform.now();
        match input {
            Input::Button { button: Button::Power, pressed, time } => {
                self.power(pressed, time);
                return;
            }
            Input::Pen { time, phase, .. } => {
                self.palm_until = time + PALM_GUARD;
                // 筆碰到能寫的頁面：自動進入手寫模式（按翻頁鍵結束）
                if phase == Phase::Down && self.stack.last().is_some_and(|screen| screen.inks()) {
                    self.set_handwriting(true);
                }
            }
            // 手寫模式完全不理觸控；平常筆剛用過時也不理（手掌）
            Input::Touch { time, .. } if self.context.handwriting || time < self.palm_until => return,
            // 手寫模式中按翻頁鍵：結束手寫模式，不翻頁（電源鍵、皮套照常休眠，休眠也會結束手寫模式）
            Input::Button { button: Button::Forward | Button::Backward, pressed, .. } if self.context.handwriting => {
                if !pressed {
                    self.set_handwriting(false);
                }
                return;
            }
            Input::Usb(connected) => {
                self.usb(connected);
                return;
            }
            Input::Touch { .. } | Input::Button { .. } | Input::Orientation(_) => {}
        }
        let time = input.time();
        let Some(gesture) = self.recognizer.feed(input) else { return };
        if let Some(time) = time.filter(|_time| throttled(&gesture)) {
            if time < self.ready_at || self.last_tap.is_some_and(|last| time - last < TAP_INTERVAL) {
                return;
            }
            self.last_tap = Some(time);
        }
        if let Gesture::Button { button: Button::Cover, pressed } = gesture {
            if !pressed {
                self.suspend();
            }
            return;
        }
        let Some(top) = self.stack.last_mut() else { return };
        let commands = top.handle(gesture, &mut self.context, &mut self.canvas);
        self.run(commands);
        if throttled(&gesture) {
            self.ready_at = self.platform.now();
        }
    }

    /// 電源鍵：短按放開時休眠，按住 `EXIT_HOLD` 以上放開時離開
    fn power(&mut self, pressed: bool, time: Seconds) {
        if pressed {
            self.power_since = Some(time);
            return;
        }
        let held = self.power_since.take().map_or(0.0, |since| time - since);
        if held >= EXIT_HOLD {
            self.finish(Outcome::Exit);
        } else {
            self.suspend();
        }
    }

    /// 接上電腦：結束手寫模式，問要不要連線（`usb_prompt`）；拔掉：關掉還開著的詢問
    fn usb(&mut self, connected: bool) {
        let asking = self.stack.last().is_some_and(|screen| screen.closes_on_unplug());
        if connected && !asking {
            if let Some(prompt) = self.usb_prompt {
                self.set_handwriting(false);
                self.run(vec![Command::Push(prompt())]);
            }
        } else if !connected && asking {
            self.run(vec![Command::Pop]);
        }
    }

    /// 打開一個畫面（例如啟動時的訊息框）
    pub fn show(&mut self, screen: Box<dyn Screen>) {
        self.run(vec![Command::Push(screen)]);
    }

    /// 整頁換成 `painter` 畫的內容、整頁重刷（休眠畫面、連線到電腦時的畫面：電子紙會一直停在這一頁）
    pub fn paint(&mut self, painter: Painter) {
        self.canvas.fill(u8::MAX);
        painter(&mut self.canvas, &self.context);
        self.platform.present(&self.canvas, self.canvas.rect(), Refresh::Full);
        self.shown = self.canvas.clone();
    }

    /// 開關手寫模式：螢幕驅動跟著切換，重畫頁尾的提示
    fn set_handwriting(&mut self, on: bool) {
        if self.context.handwriting == on {
            return;
        }
        self.context.handwriting = on;
        self.platform.set_handwriting(on);
        self.recognizer = Recognizer::default();
        self.redraw(Refresh::Partial);
    }

    /// 沒有輸入時下一次要醒來的時間（秒）：時鐘換分鐘的時候（狀態列的時鐘只到分）、該自動休眠的時候，
    /// 或有還沒寫的改動時停手幾秒後，取最早的。
    /// 中間沒有別的事要做，不用定時醒來
    #[must_use]
    pub fn next_wake(&self) -> f64 {
        let now = self.platform.now();
        // 過了整分再多等一點，醒來時時鐘一定已經換了
        let minute = 60.0 - now.rem_euclid(60.0) + MINUTE_MARGIN;
        let minutes = self.context.settings.sleep_after;
        let asking = self.stack.last().is_some_and(|screen| screen.closes_on_unplug());
        let sleep = if minutes > 0 && !asking {
            f64::from(minutes).mul_add(60.0, self.last_input - now)
        } else {
            f64::INFINITY
        };
        // 有還沒寫的改動（翻頁、寫字）時，停手 `PERSIST_AFTER` 秒就醒來寫檔：連續翻頁、寫字時不寫
        let persist = if self.stack.iter().any(|screen| screen.unsaved()) {
            self.last_input + PERSIST_AFTER - now
        } else {
            f64::INFINITY
        };
        minute.min(sleep).min(persist).max(MIN_WAKE)
    }

    /// 定時呼叫：先寫進還沒寫的改動；沒操作超過設定的時間就休眠（問要不要連線到電腦時不睡）；時鐘或電量變了就重畫狀態列
    pub fn tick(&mut self) {
        self.persist();
        let minutes = self.context.settings.sleep_after;
        let asking = self.stack.last().is_some_and(|screen| screen.closes_on_unplug());
        if minutes > 0 && !asking && self.platform.now() - self.last_input >= f64::from(minutes) * 60.0 {
            self.suspend();
            return;
        }
        if self.platform.status() != self.context.status {
            self.redraw(Refresh::Partial);
        }
    }

    fn run(&mut self, commands: Vec<Command>) {
        let mut queue = VecDeque::from(commands);
        let mut refresh: Option<Refresh> = None;
        while let Some(command) = queue.pop_front() {
            match command {
                Command::Push(screen) => {
                    let mode = if screen.is_overlay() { Refresh::Partial } else { Refresh::Full };
                    self.stack.push(screen);
                    refresh = refresh.max(Some(mode));
                }
                Command::Pop => {
                    // 關掉整頁的畫面（例如看完書回書庫）整個畫面都換了，閃一次清殘影
                    let whole = self.stack.len() > 1 && self.stack.last().is_some_and(|screen| !screen.is_overlay());
                    if self.stack.len() > 1
                        && let Some(mut closed) = self.stack.pop()
                    {
                        closed.persist(&mut self.context);
                    }
                    refresh = refresh.max(Some(if whole { Refresh::Full } else { Refresh::Partial }));
                }
                Command::Redraw(mode) => refresh = refresh.max(Some(mode)),
                Command::Painted(rect, mode) if self.batching => {
                    if let Some(rect) = rect.intersection(self.canvas.rect()) {
                        self.deferred = Some(match self.deferred {
                            Some((previous, earlier)) => (previous.union(rect), earlier.max(mode)),
                            None => (rect, mode),
                        });
                    }
                }
                Command::Painted(rect, mode) => {
                    if let Some(rect) = rect.intersection(self.canvas.rect()) {
                        self.platform.present(&self.canvas, rect, mode);
                        self.shown.copy_rect(&self.canvas, rect);
                    }
                }
                Command::Act(action) => {
                    if let Some(mode) = self.global(&action) {
                        refresh = refresh.max(Some(mode));
                    } else if let Some(top) = self.stack.last_mut() {
                        queue.extend(top.act(action, &mut self.context));
                    }
                }
            }
        }
        if let Some(mode) = refresh {
            self.redraw(mode);
        }
    }

    /// App 自己處理的動作；回傳要怎麼重畫，不是全域動作時回傳 None
    fn global(&mut self, action: &Action) -> Option<Refresh> {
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
            Action::Handwriting => {
                self.context.handwriting = true;
                self.platform.set_handwriting(true);
                Some(Refresh::Partial)
            }
            Action::Sort(_)
            | Action::ShowFilter
            | Action::Filter(_)
            | Action::ShowLight
            | Action::RescanLibrary
            | Action::Open(_)
            | Action::ShowContents
            | Action::GoToEntry(_)
            | Action::ShowBookmarks
            | Action::GoToBookmark(_)
            | Action::ShowDisplay
            | Action::NameJump(_)
            | Action::RenameJump(_)
            | Action::DeleteJump(_) => None,
        }
    }

    /// 寫進還沒寫的改動（閱讀進度、筆跡；`Screen::persist`）
    fn persist(&mut self) {
        for screen in &mut self.stack {
            if screen.unsaved() {
                screen.persist(&mut self.context);
            }
        }
    }

    /// 要離開 Zen（結束、重新開機、連線到電腦）：先寫進還沒寫的改動
    fn finish(&mut self, outcome: Outcome) {
        self.persist();
        self.outcome = Some(outcome);
    }

    fn suspend(&mut self) {
        self.persist();
        // 休眠前結束手寫模式（醒來是一般模式）
        if self.context.handwriting {
            self.context.handwriting = false;
            self.platform.set_handwriting(false);
        }
        if let Some(painter) = self.sleep_screen {
            self.paint(painter);
        }
        self.platform.suspend();
        self.last_input = self.platform.now();
        self.redraw(Refresh::Full);
    }

    /// 重畫整個畫面，送出有變的部分（`Full` 一律送整個畫面）
    pub fn redraw(&mut self, refresh: Refresh) {
        static REDRAWS: AtomicU32 = AtomicU32::new(0);
        let mut laps = Laps::start();
        let (width, height) = self.platform.size();
        if (self.canvas.width(), self.canvas.height()) != (width, height) {
            self.canvas = Canvas::new(width, height, u8::MAX);
        }
        self.context.status = self.platform.status();
        self.context.now = self.platform.unix_time();
        self.canvas.fill(u8::MAX);
        let first = self.stack.iter().rposition(|screen| !screen.is_overlay()).unwrap_or(0);
        for screen in self.stack.iter_mut().skip(first) {
            screen.draw(&mut self.canvas, &self.context);
        }
        laps.lap("畫");
        let changed =
            if refresh == Refresh::Full { Some(self.canvas.rect()) } else { self.canvas.changed_rect(&self.shown) };
        laps.lap("比對");
        if let Some(rect) = changed {
            self.platform.present(&self.canvas, rect, refresh);
            laps.lap("送出");
            if self.shown.rect() == self.canvas.rect() {
                self.shown.copy_rect(&self.canvas, rect);
            } else {
                self.shown = self.canvas.clone();
            }
            // 螢幕更新要上百毫秒，這段空檔讓最上層準備下一步（例如下一章的排版）
            if let Some(top) = self.stack.last_mut() {
                top.idle(&self.context);
            }
            laps.lap("準備");
        }
        laps.report(&REDRAWS, format_args!("重畫（{refresh:?}）"));
    }
}
