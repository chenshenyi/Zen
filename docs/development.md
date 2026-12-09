# 開發

## 環境

只需要 [mise](https://mise.jdx.dev)。新 clone 先 `mise trust`，再 `mise install`：裝好固定版本的 Rust（含 ARM 目標
`armv7-unknown-linux-musleabihf`）、sloc-guard、cargo-deny、cargo-machete、git-lfs、betterleaks，並把 git hooks 指到 `.config/git/hooks`。
不需要 Docker、交叉編譯的 gcc 或 Kobo 的 SDK：連結用 Rust 附的 rust-lld（`.cargo/config.toml`），musl 靜態連結。

## mise 任務

| 任務 | 做什麼 |
|---|---|
| `mise run kobo` | 編譯 Kobo 版、複製到接上 USB 的 Kobo，再退出（`-- --no-eject` 不退出） |
| `mise run build` | 只編譯並組好 `target/zen-dist/`（`zen/` 對應裝置上的 `.adds/zen/`，含 `VERSION`：「版本 commit」；`nm/zen` 是 NickelMenu 的選單項目與按鈕的名字、圖示設定；圖示的 SVG 在 `packaging/kobo/nm/`，這裡用 resvg 畫成 PNG）；Zen Management 打包時把它放進 .app（下載不到 release 時的備用） |
| `mise run release` | 重新編譯、把 `target/zen-dist/` 壓成 `zen-dist.tar.gz`，發佈成 GitHub release `v<Cargo.toml 的版本>`；Zen Management 的「安裝 Zen」預設下載最新 release 的這個檔（檔名固定）。要先 commit 並 push 到 `master`，同一個版本只發佈一次，再發佈先升 `version` |

| `mise run sim -- <參數>` | 模擬器（下一節） |
| `mise run screenshots` | 重新產生 `docs/screenshots/` |
| `mise run check` | commit 前的全部檢查：格式、LFS 大檔、密鑰、資料夾規模、Mac 與 Kobo 目標的 clippy、測試、cargo-deny、cargo-machete |
| `mise run fmt` | 格式化 |

`mise tasks` 列出全部。

## 模擬器

`zen-sim` 在 Mac 上跑跟裝置上同一個 `app::App`，只是 `Platform` 換成 `sim::Simulator`（1440×1920、時間從 09:41 開始、電量 82%）。
照操作腳本一步步送輸入，`shot` 的地方把「已經送到螢幕的內容」存成 PNG：漏送的更新會在截圖上看得出來。

```sh
mise run sim -- --samples build/sample                        # 產生合成的書庫與書目（8 本 EPUB、3 本 PDF）
mise run sim -- --root build/sample --out build/out 腳本.txt
```

`--root` 是 Zen 的資料夾，配置同 `Paths::under`：`config/`（設定）、`data/`（書目、進度、筆跡）、`data/books/`（書）、
`cache/`、`state/`；同一個資料夾重跑會接著上次的狀態。`--font` 指定字型（預設 `assets/fonts/Iansui-Regular.ttf`）。

腳本一行一個動作，`#` 之後是註解，座標是目前方向下的螢幕像素：

| 動作 | 意思 |
|---|---|
| `tap x y`、`hold x y` | 點一下、長按 |
| `swipe x1 y1 x2 y2` | 滑動 |
| `press forward\|backward\|power [秒]` | 翻頁鍵、電源鍵；可指定按住幾秒（電源鍵按住 3 秒以上是離開） |
| `draw x1 y1 x2 y2 …` | 手寫筆畫一筆；`erase …` 按著橡皮擦鍵畫過去 |
| `wait 秒` | 時間往前走 |
| `shot 名稱` | 存 `<輸出>/名稱.png`；`shot-asleep 名稱` 存最後一次休眠時的螢幕 |

跑完每張截圖印一行：這段期間送了幾次更新、其中幾次全畫面閃、更新範圍的外框。改畫面時順便看這行有沒有變大。

截圖（`mise run screenshots`）的腳本在 `packaging/screenshots/`，書是 `zen-sim --samples` 產生的，內文是這個專案自己寫的。

## 在 Kobo 上

- 裝置上的程式：`/mnt/onboard/.adds/zen/`（`zen`、`zen.sh`、`fonts/`、`icons/`、`LICENSE`），NickelMenu 的項目在 `/mnt/onboard/.adds/nm/zen`。
  `mise run kobo` 只新增或覆蓋這些檔，不刪裝置上的任何東西。設定、書與書目照 XDG 放在 `/mnt/onboard` 底下（`formats.md`）。
- `zen.sh`（`packaging/kobo/`）先把自己複製到 `/tmp` 再執行，停掉 Nickel 與 Wi-Fi、執行 Zen；Zen 要連線到電腦時分享儲存空間、結束後再開 Zen，其他時候重新開機或把 Nickel 開回來；輸出在 `.local/state/zen/zen.log`（上一次的改名成 `zen.log.old`），含選到的輸入裝置、觸控面板範圍、開頭 20 筆觸控事件、第一次出現筆之後的 80 筆原始事件、手寫模式的開關與在線上的核心、USB 線的接上與拔掉（各電源的 `online`）與連線到電腦的每一步、
  所有電源裝置與選到的電池、每次休眠與醒來的 `wakeup_count`／`pm_wakeup_irq` 與醒來後收到的輸入（實機除錯用）。
  每寫一行就 `fsync`：強制關機時沒寫回的檔案在 FAT 上會變成別的檔案的舊資料。
- 硬體介面（螢幕的 ioctl、觸控與按鍵、前光、電池、休眠）記在 `hardware.md`。還沒在實機確認的：時鐘的時區、轉向後翻頁鍵的方向、連線到電腦。

## 程式結構

| 模組 | 內容 |
|---|---|
| `base` | 幾何、數值轉換（lint 擋掉 `as` 與整數除法，一律經這裡）、紀錄、原子寫檔 |
| `render` | 灰階畫布與點陣化（自己寫的反鋸齒）、圖示（`assets/icons/` 的 SVG）、圖片解碼、文字（HarfRust 排字、skrifa 取字形） |
| `data` | 資料夾位置（XDG）、書庫（書目與自訂欄位、找書與識別碼、排序與篩選、閱讀進度）、設定、筆跡 |
| `document` | ZIP、寬鬆的 XHTML 斷詞、EPUB（套件文件、目錄、內文）、排版（分行、禁則、分頁）、PDF（hayro） |
| `app` | `App`：畫面堆疊、指令、重畫與差異更新；`Platform` 介面 |
| `ui` | 書庫首頁、閱讀畫面（EPUB／PDF、目錄、手寫筆）、選單與對話框、共用元件 |
| `input` | 觸控、筆、按鍵的事件型別 |
| `device` | 依功能找輸入裝置、原始輸入事件的解碼（各平台都編譯、有測試）；`device::kobo` 只在 Linux 編譯：螢幕、輸入執行緒、前光、電池、時鐘、休眠 |
| `sim` | 模擬器、操作腳本、合成的書庫 |

畫面更新：每次重畫整張畫布，跟螢幕上的內容比對出變動的矩形，只送那一塊；疊加的選單與對話框關掉時用一般更新，
關掉整頁（例如從閱讀回書庫）時全畫面重刷，翻頁每 `full-refresh-every` 頁重刷一次。筆跡直接畫在畫布上、用最快的 DU 波形送出；主迴圈一次收齊排隊中的輸入（筆在寫時多等 12 毫秒湊一批），
一批畫好的筆跡合併成一次螢幕更新（`App::inputs`），面板每秒上百筆回報時更新不會排隊、互相碰撞。
螢幕送出後（電子紙更新要上百毫秒）App 呼叫最上層畫面的 `idle`：EPUB 在章尾或章首前兩頁先排好相鄰的章，
換章時不用等排版；離目前超過一章的排版丟掉，記憶體不隨讀過的章數增加。PDF 另由背景執行緒先轉好下一頁。

點擊節流：點擊、長按、滑動與翻頁鍵（放開時）兩次之間至少隔 `TAP_INTERVAL`（0.25 秒），而且發生時間早於上一次處理完的
（處理中進來排隊的）直接丟掉，點太快不會累積成一串延遲。比較用的時間是事件本身的時間與 `Platform::now`（Kobo 上都是
`CLOCK_REALTIME`）。手寫筆、橡皮擦、電源鍵不受限制。

手寫筆：筆最後一次碰到螢幕後 `PALM_GUARD`（0.6 秒）內的觸控丟掉（手掌）。筆碰到能寫的頁面（`Screen::inks`，目前是 PDF）就自動進入手寫模式，PDF 上方列的筆也可以
（`Context::handwriting`）：觸控完全不理，按翻頁鍵結束（那一下不翻頁），休眠也會結束；螢幕驅動同時切到手寫模式
（`Platform::set_handwriting`，見 `hardware.md`「手寫模式」）。抬筆時那一筆的範圍用灰階重畫一次（`Inked::Finished`），
補回快速模式畫不出的灰階；寫到一半整頁重畫時也畫出正在寫的那一筆。

自動休眠：每次輸入記下時間（`App::last_input`），超過 `sleep-after` 分鐘沒輸入就休眠；問要不要連線到電腦時不睡，醒來後重新算。

省電：閒著時不定時醒來。主迴圈等輸入，最久等到 `App::next_wake`（時鐘換分鐘、或該自動休眠的時候，取早的），醒來呼叫 `App::tick`；
觸控執行緒只有在筆抬起、等著看會不會接回的 0.1 秒內定時醒來，其他時候阻塞在 `poll` 等輸入；按鍵執行緒阻塞在 `read`；
看 USB 線的執行緒等核心的 uevent（另外 30 秒重讀一次）。手寫模式打開的第二個核心在結束手寫模式時關回去。
`zen.sh` 啟動時把停掉 Nickel 後還在跑的程式與 CPU 的狀態（線上的核心、調速方式、頻率）寫進記錄檔。

寫檔延後：閱讀進度與筆跡改了先記在記憶體（書庫馬上看得到），寫檔（暫存檔、fsync、rename，在 FAT 上慢）等停手 5 秒
（`PERSIST_AFTER`，`App::next_wake` 會在那時醒來）、休眠、離開 Zen 或關掉閱讀畫面時才做（`Screen::unsaved`／`persist`）。
翻頁、抬筆不用等寫檔；連續翻頁、寫字時只在停下來後寫一次。代價是當機或斷電時可能少記最後幾秒。

PDF 預先畫頁：一條背景執行緒（`document::pdf::prefetch`）自己開一份 PDF、整本只解析一次；每次畫面送出後（`Screen::idle`）
送一份依優先順序的清單：下一頁、這頁跳轉標記要去的頁、上一頁（快取 6 頁）。新清單取代還沒畫的舊清單；要看的頁還在排隊就提到最前面等它，
沒排過就在主執行緒直接畫。

計時記錄（`base::timing::Laps`）：重畫分「畫／比對／送出／準備」四段，PDF 每頁畫多久；只在裝置上寫進 `zen.log`，
每種前 30 次都寫、之後只寫超過 150 ms 的，用來找哪一步慢。
