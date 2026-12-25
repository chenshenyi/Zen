# 開發

工作規則（分支、`mise run check`、lint、資料夾規模、授權）見 `.claude/CLAUDE.md`。

## 環境

只需要 [mise](https://mise.jdx.dev)。新 clone 先 `mise trust`，再 `mise install`：裝好固定版本的 Rust（含 ARM 目標
`armv7-unknown-linux-musleabihf`）、sloc-guard、cargo-deny、cargo-machete、git-lfs、betterleaks、resvg，並設定 git hooks。
不需要 Docker、交叉編譯的 gcc 或 Kobo 的 SDK：用 Rust 附的 rust-lld 連結（`.cargo/config.toml`），musl 靜態連結。

## mise 任務

設定在 `.config/mise/config.toml`，`mise tasks` 列出全部。

| 任務 | 做什麼 |
|---|---|
| `kobo` | 先 `build`，再複製到接上 USB 的 Kobo（`/Volumes/KOBOeReader`）並退出；`-- --no-eject` 不退出。只新增或覆蓋，不刪裝置上的檔 |
| `build` | 編譯 Kobo 版並組好 `target/zen-dist/`：`zen/` 對應裝置上的 `.adds/zen/`（執行檔、`zen.sh`、字型、NickelMenu 按鈕的 PNG 圖示、`LICENSE`、`VERSION`、給 Zen Management 的設定 schema 與 layout），`nm/zen` 對應 `.adds/nm/zen`（選單項目）。圖示的 SVG 在 `packaging/kobo/nm/`，建置時用 resvg 轉成 PNG |
| `release` | 重新編譯、把 `target/zen-dist/` 壓成 `zen-dist.tar.gz`（附 `zen-dist.tar.gz.sha256`），發佈成 GitHub release `v<Cargo.toml 的版本>`（Zen Management 安裝時下載它）。要先 push 到 `master`；同一個版本只發佈一次，再發佈先升 `version` |
| `sim -- <參數>` | 模擬器（下一節） |
| `screenshots` | 重新產生 `docs/screenshots/` |
| `fmt` | 格式化 |
| `check` | commit 前的全部檢查，依序跑 `fmt:check`、`lint:large-files`、`secrets`、`tree`、`lint`、`lint:kobo`、`test`、`deny`、`machete`（各自也能單獨跑） |

`secrets:staged` 與 `lint:large-files:staged` 是 git pre-commit hook 呼叫的。

## 模擬器

`zen-sim` 在 Mac 上跑跟裝置同一個 `app::App`，`Platform` 換成 `sim::Simulator`（1440×1920、時間從 09:41 開始、電量 82%）。
照操作腳本送輸入，`shot` 時把「已經送到螢幕的內容」存成 PNG：漏送的更新在截圖上看得出來。

```sh
mise run sim -- --samples build/sample                        # 產生合成的書庫與書目（8 本 EPUB、3 本 PDF）
mise run sim -- --root build/sample --out build/out 腳本.txt
```

`--root` 是 Zen 的資料夾，配置同 `Paths::under`：`config/`、`data/`（書目、進度、筆跡）、`data/books/`（書）、`cache/`、`state/`；
同一個資料夾重跑會接著上次的狀態。`--font` 指定字型（預設 `assets/fonts/Iansui-Regular.ttf`）。

腳本一行一個動作，`#` 之後是註解，座標是目前方向下的螢幕像素：

| 動作 | 意思 |
|---|---|
| `tap x y`、`hold x y` | 點一下、長按 |
| `swipe x1 y1 x2 y2` | 滑動 |
| `press forward\|backward\|power [秒]` | 翻頁鍵、電源鍵；可指定按住幾秒（電源鍵按住 3 秒以上是離開） |
| `draw x1 y1 x2 y2 …` | 手寫筆畫一筆；`erase …` 按著橡皮擦鍵畫過去 |
| `wait 秒` | 時間往前走（時鐘、自動休眠跟著動） |
| `idle 秒` | 照裝置的執行迴圈過這段時間、沒有輸入（等到 `App::next_wake` 才醒來 `tick`），印出這段時間的活動；中途休眠就睡到結束 |
| `shot 名稱` | 存 `<輸出>/名稱.png`；`shot-asleep 名稱` 存最後一次休眠時的螢幕 |

跑完每張截圖印一行：期間送了幾次更新、其中幾次全畫面閃、更新範圍的外框。改畫面時順便看這行有沒有變大。

`mise run screenshots` 用 `zen-sim --samples` 的書，照 `packaging/screenshots/*.txt` 的腳本截圖。

## 在 Kobo 上

- 程式在 `/mnt/onboard/.adds/zen/`，NickelMenu 的項目在 `/mnt/onboard/.adds/nm/zen`；設定與書的位置見 [formats.md](formats.md)。
- `zen.sh`（`packaging/kobo/`）停掉 Nickel、執行 Zen，結束後依標記檔重新開機、連線到電腦或開回 Nickel；步驟見 [hardware.md](hardware.md)「啟動、退出與休眠」「連線到電腦」。
- 不留任何記錄：Zen 不寫記錄檔、標準輸出與錯誤（`.config/clippy.toml` 的 `disallowed-methods`／`disallowed-macros` 擋 `stdout`、`stderr`、
  附加寫入、`syslog` 與 `print!` 類巨集；只有 Mac 上的 `zen-sim` 用 `#[expect]` 印結果），`zen.sh` 的輸出一開始就丟到 `/dev/null`
  （`data::paths` 的測試檢查腳本的重新導向只到 `/dev`、`/proc`、`/sys`）。錯誤一律略過或照原本的方式還原（例如 `settings.toml.bad`）。
- 還沒在實機確認的行為在 [hardware.md](hardware.md) 標明「還沒在實機確認」。

## 程式結構

`src/bin/` 有兩個執行檔：`zen`（裝置）與 `zen-sim`（模擬器），其餘是共用的函式庫。

| 模組 | 內容 |
|---|---|
| `base` | 幾何、數值轉換（lint 擋掉 `as` 與整數除法，一律經這裡）、紀錄、原子寫檔、計時 |
| `render` | 灰階畫布與點陣化（自己寫的反鋸齒）、圖示（`assets/icons/` 的 SVG）、圖片解碼、文字（HarfRust 排字、skrifa 取字形） |
| `data` | 資料夾位置（XDG）、書庫（書目與自訂欄位、找書與識別碼、排序與篩選、閱讀進度）、設定、筆跡 |
| `document` | ZIP、寬鬆的 XML／XHTML 斷詞、EPUB（套件文件、目錄、內文）、排版（分行、禁則、分頁）、PDF（hayro、目錄、預先畫頁） |
| `app` | `App`：畫面堆疊、指令、重畫與差異更新；`Platform` 介面 |
| `ui` | 書庫首頁、閱讀畫面（EPUB／PDF、目錄、書籤、跳轉、手寫筆）、選單與對話框、休眠畫面、共用元件與尺寸 |
| `input` | 觸控、筆、按鍵的事件型別；從觸控組出手勢 |
| `device` | 找輸入裝置、解碼原始事件、判斷醒來是不是使用者叫的（各平台都編譯、有測試）；`device::kobo` 只在 Linux 編譯：螢幕、輸入執行緒、前光、電池、時鐘、休眠、核心開關 |
| `sim` | 模擬器、操作腳本、合成的書庫 |

## 設計筆記

**畫面更新**：每次重畫整張畫布，跟螢幕上的內容比對出變動的矩形，只送那一塊。關掉疊加的選單與對話框用一般更新，
關掉整頁（例如從閱讀回書庫）全畫面重刷，翻頁每 `full-refresh-every` 頁重刷一次。
螢幕送出後（電子紙更新要上百毫秒）App 呼叫最上層畫面的 `idle`：EPUB 在章尾或章首前兩頁先排好相鄰的章，
換章不用等排版；離目前超過一章的排版丟掉，記憶體不隨讀過的章數增加。

**PDF 預先畫頁**：一條背景執行緒（`document::pdf::prefetch`）自己開一份 PDF、整本只解析一次；每次畫面送出後（`Screen::idle`）
送一份依優先順序的清單：下一頁、這頁跳轉標記要去的頁、上一頁（快取 6 頁）。新清單取代還沒畫的舊清單；要看的頁還在排隊就提到最前面等它，
沒排過就在主執行緒直接畫。

**點擊節流**：點擊、長按、滑動與翻頁鍵（放開時）兩次之間至少隔 `TAP_INTERVAL`（0.25 秒）；發生時間早於上一次處理完的
（處理中進來排隊的）直接丟掉，點太快不會累積成一串延遲。比較的是事件本身的時間與 `Platform::now`（Kobo 上都是
`CLOCK_REALTIME`）。手寫筆、橡皮擦、電源鍵不受限制。
手指碰到時另外送「按下」（`Gesture::Press`），不算進間隔（不然緊接著抬起的點一下會被擋），只丟掉處理中進來的；
目前只有跳轉標記用它（一碰到就跳，閱讀頁把這次抬起的手勢略過）。

**手寫筆**：筆最後一次碰到螢幕後 `PALM_GUARD`（0.6 秒）內的觸控丟掉（手掌）。筆碰到能寫的頁面（`Screen::inks`，目前是 PDF）
就進入手寫模式（`Context::handwriting`），進入前先呼叫 `Screen::start_handwriting` 收起叫出的上下列：觸控完全不理，按翻頁鍵結束（那一下不翻頁），休眠也會結束；
螢幕驅動同時切到手寫模式（`Platform::set_handwriting`，見 [hardware.md](hardware.md)「手寫模式」）。
筆跡直接畫在畫布上、用最快的 DU 波形送出；主迴圈一次收齊排隊中的輸入（筆在寫時多等 12 毫秒湊一批），
一批筆跡合併成一次螢幕更新（`App::inputs`），面板每秒回報上百筆時更新不會排隊、互相碰撞。
抬筆時那一筆的範圍用灰階重畫一次（`Inked::Finished`），補回快速模式畫不出的灰階；寫到一半整頁重畫時也畫出正在寫的那一筆。

**自動休眠**：每次輸入記下時間（`App::last_input`），超過 `light-off-after` 分鐘沒輸入先關前光（`App::dimmed`，不改設定，下一個輸入或醒來時開回來，`app/power/`），超過 `sleep-after` 分鐘就休眠；問要不要連線到電腦時不睡，醒來後重新算。休眠時把時限（`power-off-after` 減掉已經睡的）交給 `Platform::suspend`，回傳 `Woke::Timeout` 就以 `Outcome::PowerOff` 結束；`App::asleep_since` 在使用者叫醒或有輸入時才清掉，一直自己醒來（`Woke::Restless`）、醒著又睡回去都接著算。

**淺睡**（`standby-after`，`app/power/standby.rs`）：停手到時間就呼叫 `Platform::standby`，時限是到關前光或休眠的秒數（裝置用 RTC 鬧鐘叫醒）。`Standby::Refused` 的重試間隔從 2 秒加倍到 60 秒，有輸入才重算；醒來後至少醒著 2 秒，等叫醒它的輸入送到。背景畫頁中（`Screen::busy`）先不睡。模擬器的 `standby` 直接把時間推到時限。

**省電模式**（`power-saving`）：`Document::prepare` 直接返回，PDF 不送背景畫頁、EPUB 不排前後章（離目前超過一段的排版照樣丟掉）。

**觸控鎖定**（`Context::touch_locked`）：`App::input` 一開始就丟掉觸控與筆（不算操作，照樣關燈、休眠），短按電源鍵解除、不休眠；`App::suspend` 也會解除。

**耗電**：電子紙更新與 CPU 醒來最耗電。`App` 記下醒著時做了多少事（`app/power/activity.rs`：定時醒來、輸入、重畫、各種螢幕更新的次數與面積、
螢幕更新後的預先準備），休眠、離開時那段留在 `App::previous_activity`；只計數。
在 Mac 上用操作腳本的 `idle 秒` 看閒著時執行迴圈會醒來做什麼，例如閱讀時停在一頁不動、書庫開著不動。
2026-12-10 實機量過一次（那時每次重畫、觸控都寫記錄檔）：休眠約 0.9 小時電量沒掉，醒著約每小時 10%。

**省電**：閒著時不定時醒來。主迴圈等輸入，最久等到 `App::next_wake`（該關前光、該自動休眠或該寫檔的時候，取早的），醒來呼叫 `App::tick`（不重畫）；
狀態列的時鐘與電量不主動重畫，畫面因為別的原因重畫時才跟著換（`App::redraw` 每次讀時間與電量），書庫開著不動也不會每分鐘醒來；
觸控執行緒只在筆抬起、等著看會不會接回的 0.1 秒內定時醒來，其他時候阻塞在 `poll`；按鍵執行緒阻塞在 `read`；
不偵測 USB 線（連線只從主選單進入），沒有看線的執行緒。啟動時只留第一個核心（`power::offline_other_cores`），手寫模式才打開第二個、結束時關回去。CPU governor 用 `powersave`，手寫模式除外（[hardware.md](hardware.md)「手寫模式」）。
編譯照 Sage 的 Cortex-A7（`.cargo/config.toml`、`packaging/build.sh` 的 `target-cpu=cortex-a7`：硬體整數除法、VFPv4），一個編譯單元、fat LTO。

**寫檔延後**：閱讀進度與筆跡改了先記在記憶體（書庫馬上看得到），等停手 5 秒（`PERSIST_AFTER`）、休眠、離開 Zen
或關掉閱讀畫面時才寫（`Screen::unsaved`／`persist`，經 `storage::write_atomically`，在 FAT 上慢）。
翻頁、抬筆不用等寫檔，連續翻頁、寫字只在停下來後寫一次；代價是當機或斷電時可能少記最後幾秒。
