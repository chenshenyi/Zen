# Zen

Kobo Sage 專用的電子書閱讀器。從 Kobo 的 NickelMenu 啟動，取代原廠的閱讀介面：

- 書庫：跟 Kobo 原廠的分開（書放在 Kobo 不會掃描的隱藏資料夾）。欄位全部自訂（例如書名、作者、書櫃、集數，
  文字或數字、單一或多個值），在 Mac 上用 [Zen Management](https://github.com/chenshenyi/ZenManagement) 編輯；
  Zen 依任一欄位排序、篩選，顯示閱讀進度。
- EPUB：繁體中文優先的排版（標點禁則、段首縮排），可切換直排（由上往下、由右往左，西文轉向）；可調字級、行高、段距、留白，有目錄、書籤與進度條。
- PDF：預先準備下一頁，PDF 的大綱當作目錄；可用 Kobo Stylus 在頁面上畫線、用橡皮擦鍵整筆擦掉。
- 前光亮度與色溫、螢幕旋轉、休眠（可放自己的螢幕保護圖，沒操作一段時間先關前光、再自動休眠，睡太久沒人叫醒就關機）、重新開機、連線到電腦、回到 Kobo 原廠介面。

> 開發中。

| 書庫 | 依欄位篩選 | EPUB | 目錄 | PDF 與手寫筆 |
|---|---|---|---|---|
| ![書庫](docs/screenshots/home.png) | ![篩選](docs/screenshots/filter-values.png) | ![EPUB](docs/screenshots/reading.png) | ![目錄](docs/screenshots/contents.png) | ![PDF](docs/screenshots/pdf-ink.png) |

截圖用合成的書產生。

## 安裝

Zen 從 [NickelMenu](https://pgaskin.net/NickelMenu/) 啟動。一般用 [Zen Management](https://github.com/chenshenyi/ZenManagement) 的「安裝 Zen」：
它會下載[最新的 release](https://github.com/chenshenyi/Zen/releases/latest)（`zen-dist.tar.gz`）裝到 Kobo；Kobo 上沒有 NickelMenu 時一起放它的安裝檔，
退出 USB 後 Kobo 會先安裝 NickelMenu 並重新開機。之後點主畫面底下的「Zen」（NickelMenu 的按鈕，換成 Zen 的名字與圖示）。

從原始碼編譯與安裝見 [`docs/development.md`](docs/development.md)。

## 使用

- 書庫：點書打開；右上角是篩選（選欄位、勾選值，可以勾很多個；選項最前面的「（未設定）」是這個欄位沒有值的書：同一個欄位符合任一個、不同欄位都要符合；返回書庫時套用）、排序（最近閱讀、加入時間、檔名或任一個欄位；第一項顯示目前是正序或反序，點一下就切換）與主選單（前光、旋轉螢幕、翻轉螢幕、省電模式、連線到電腦、重新開機、離開 Zen 回到 Kobo）；左右滑動或點底部箭頭翻頁。
- 閱讀：點畫面左右三分之一或按翻頁鍵翻頁（直排時點左邊是下一頁），點中間叫出上方列（返回、書籤）與下方的進度條和分頁列。
  點進度條或在上面滑動跳到那個位置；分頁列預設是目錄、書籤、顯示調整、燈光調整、旋轉、跳轉。
  - 顯示調整：文字方向（橫排或直排）、字級、行高、段距（段落之間另外的空白，跟行高分開）、留白、多久全畫面重刷；PDF 只有重刷。
  - 目錄、書籤、跳轉標記三個清單的右上角都是同樣三個鍵（目錄、書籤、跳轉標記），目前這個反白，點另外兩個直接切換；清單不顯示時間與電量。
  - 書籤：列出所有書籤（所在的章與位置，PDF 是頁碼），點一項跳過去。
  - 分頁列放哪些按鈕可以在 Zen Management 的「設定」頁改（例如把「旋轉」換成「翻轉」：上下顛倒）。
- 跳轉標記（讀譜時反覆來不及翻）：在要放標記的那頁按分頁列的「跳轉」打開跳轉標記清單，點第一項「新增跳轉標記」，
  用進度條、翻頁鍵或點左右翻到要跳去的地方，按「確認標記」再選名稱（預設是頁數，或反覆、D.C.、D.S.、Coda、Fine、A～D 段），就回到原本那頁。
  標記顯示在那頁的頁尾左邊，手指一碰到就跳過去（不等抬起）；一頁可以有好幾個。清單裡點已有的標記可以改名或刪除。
- 翻頁鍵跟著螢幕方向：直式時上面那顆是上一頁；轉向後，畫面上在左邊或上面的那顆是上一頁。
- PDF 手寫：筆碰到頁面就進入手寫模式，叫出的上方列與分頁列同時收起來；按著筆的橡皮擦鍵畫過去，碰到的筆畫整筆刪掉。
  手寫模式只收手寫筆、觸控關閉，螢幕改用快速更新；按任一個翻頁鍵結束（那一下不翻頁）。
- 連線到電腦：接上 USB 線後從書庫的主選單選「連線到電腦」，電腦就看得到 Kobo（不用先離開 Zen；接上線時 Zen 不會自己問）。
  連線時 Zen 暫停，在電腦上退出 Kobo 或拔掉線後自動回到 Zen。
- 電源鍵：短按休眠、再按一下喚醒；**按住 3 秒以上再放開**就離開 Zen 回到 Kobo（觸控沒反應時也能用）。
  連電源鍵都沒反應時，按住電源鍵約 20 秒強制關機，再開機就是原本的 Kobo（Zen 不會自動啟動）。
- 書放在 Kobo 的 `.local/share/zen/books/`，書目（各書的欄位）是同一層的 `library.json`；平常用 Zen Management 匯入與編輯。
  直接把 EPUB、PDF 複製進 `books/` 也可以，沒有書目的書用檔名顯示。
- 螢幕保護圖放在 `.local/share/zen/screensaver/`（PNG、JPEG），平常用 Zen Management 的「螢幕保護」頁加入與移除；每次休眠挑一張。
- 沒操作 10 分鐘自動休眠；也可以設定沒操作幾分鐘先關前光（預設不關，一碰就開回來）。兩個都在 Zen Management 的「設定」頁改，0 是不做。
  主選單的「省電模式」打勾後，閱讀時不預先準備下一頁（PDF 不在背景畫、EPUB 不先排下一章），翻到才做，翻頁會慢一點。
  閱讀 EPUB 時「顯示調整」的「文字灰階」選「黑白」，沒有圖片的頁改用較快的黑白更新：原理上省一點電（沒有實測），字的邊緣較粗、殘影多一些。
  休眠後 24 小時沒人叫醒就自動關機（螢幕停在「已關機」，按住電源鍵開機回到 Kobo），時數是 `settings.toml` 的 `power-off-after`，0 不關機；筆的粗細等其他設定在 `.config/zen/settings.toml`（格式見 [docs/formats.md](docs/formats.md)）。
- Zen 不留任何記錄檔（省電、少寫快閃記憶體）；舊版留下的 `.local/state/zen/zen.log` 啟動時刪掉。

## 已知限制

- 只支援 Kobo Sage。需要 NickelMenu；底下按鈕的名字與圖示用的是 NickelMenu 的實驗性設定，NickelMenu 改版後可能變回原本的樣子（功能不受影響）。
- 點「Zen」按鈕會先跳出只有一項的選單，要再點一次（NickelMenu 的按鈕一律先開選單）。
- 在 Zen 裡連線到電腦還沒在實機確認；失敗時 Zen 會顯示原因，可以先離開 Zen 再用 Kobo 原本的方式連線。
- 狀態列的時鐘與電量不會自己更新，畫面因為翻頁、開選單等原因重畫時才跟著換（省電；閱讀時看到的是上一次重畫的時間）。
- 時鐘用系統時區，還沒確認是否等於 Kobo 裡設定的時區；轉向後翻頁鍵的方向是照觸控的座標轉換推算的，還沒在實機確認。
- EPUB 只支援常見的 XHTML 與少量樣式（標題、段落、圖片、分隔線）；不支援 DRM 的書。
- 執行 Zen 時 Wi-Fi 關閉、Kobo 的同步停止；離開後 Nickel 重新啟動。

## 授權

MIT（見 `LICENSE`）。內附的字型 [Iansui（芫荽）](https://github.com/ButTaiwan/iansui) 是 SIL Open Font License 1.1（`assets/fonts/Iansui-OFL.txt`）。
