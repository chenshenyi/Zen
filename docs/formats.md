# Zen 存在 Kobo 上的檔案

照 [XDG Base Directory](https://specifications.freedesktop.org/basedir-spec/latest/) 放；Kobo 上 Zen 的 `HOME` 是 `/mnt/onboard`
（`zen.sh` 只對 zen 這個程序設定）。`XDG_*_HOME` 是絕對路徑時用它，否則用下表的預設位置。
這些都是以「.」開頭的資料夾：Kobo 不會掃描、不會匯入裡面的書，Zen 的書庫跟 Kobo 原廠的分開。

| 資料夾 | Kobo 上的位置 | 內容 |
|---|---|---|
| 設定 `$XDG_CONFIG_HOME/zen/` | `/mnt/onboard/.config/zen/` | `settings.toml` |
| 資料 `$XDG_DATA_HOME/zen/` | `/mnt/onboard/.local/share/zen/` | `books/`（書檔）、`library.json`（書目）、`setlist.json`（演出清單）、`progress/`、`ink/`、`screensaver/` |
| 快取 `$XDG_CACHE_HOME/zen/` | `/mnt/onboard/.cache/zen/` | `scan.json`（找書的快取，可以整個刪掉） |
| 狀態 `$XDG_STATE_HOME/zen/` | `/mnt/onboard/.local/state/zen/` | `.reboot`、`.poweroff`、`.usb` |

程式本身在 `/mnt/onboard/.adds/zen/`（NickelMenu 的慣例，內容見 [development.md](development.md)）。
其中 `settings-schema.toml`、`settings-layout.toml` 是 Zen Management 改設定時照的兩份檔（見下面「設定的 schema 與 layout」），
讓 Zen 加設定時只要型別是 Zen Management 認得的，就不必等它更新。
舊版放在 `.adds/zen/` 的 `settings.toml`、`progress/`、`ink/` 第一次啟動時搬到上面的位置（新位置已經有的不覆蓋），
舊的 `library.json`（當時只是找書的快取）刪掉。

Zen 寫的設定、進度、筆跡與 `scan.json` 都經 `base::storage::write_atomically`：先寫同一個資料夾的 `<檔名>.part`、fsync，
再 rename 取代（`.reboot`、`.poweroff`、`.usb` 是空檔，直接建立）。讀不懂的檔案當作沒有（用預設值），不讓程式停下來。Zen 不留任何記錄（沒有記錄檔、不寫標準輸出／錯誤，lint 擋），舊版的 `zen.log`、`zen.log.old` 由 `zen.sh` 刪掉。

| 檔案 | 誰寫 | 內容 |
|---|---|---|
| `books/` | Zen Management（或手動複製） | EPUB（`.epub`、`.kepub`）、PDF，副檔名不分大小寫；可以有子資料夾，以「.」開頭的略過 |
| `library.json` | Zen Management；Zen 只讀 | 自訂欄位的定義與每本書的值（下面） |
| `setlist.json` | Zen Management；Zen 只讀 | 演出清單（下面） |
| `settings.toml` | Zen 與 Zen Management | 設定（下面）；USB 連線時 Zen 沒在跑，兩邊不會同時寫 |
| `screensaver/` | Zen Management（或手動複製）；Zen 只讀 | 螢幕保護圖：PNG、JPEG（以「.」開頭的略過）。休眠時依時間挑一張、等比例放進整個畫面；沒有圖時畫「Zen 休眠中」 |
| `progress/<識別碼>.json` | Zen | 每本書的閱讀進度、書籤與跳轉標記 |
| `ink/<識別碼>.json` | Zen | 每本 PDF 的筆跡 |
| `scan.json` | Zen | 書檔的路徑、大小、修改時間與識別碼，沒變的檔不重算識別碼 |
| `.reboot` | Zen | Zen 結束時要重新開機才會有；`zen.sh` 看到後刪掉並重新開機 |
| `.poweroff` | Zen | Zen 休眠太久沒人叫醒、要關機才會有；`zen.sh` 看到後刪掉並關機 |
| `.usb` | Zen | Zen 結束時要連線到電腦才會有；`zen.sh` 看到後刪掉、分享儲存空間，再開 Zen |

## 書的識別碼

檔案大小（u64、little-endian 8 位元組）接著檔案開頭最多 64 KiB，算 64 位元 FNV-1a，寫成 16 個小寫十六進位字元。
只讀開頭，大的 PDF 也很快；書改名或搬資料夾後，進度、筆跡與書目仍對得上。

## library.json

```json
{
  "version": 2,
  "fields": [
    {"name": "書名", "type": "text", "show": "title", "filter": false},
    {"name": "作者", "type": "tag", "show": "detail"},
    {"name": "書櫃", "type": "tag", "show": "none"},
    {"name": "集數", "type": "number", "show": "detail"}
  ],
  "books": [
    {"id": "0123456789abcdef", "file": "小說/某本書.epub", "added": 1800000000,
     "values": {"書名": ["某本書"], "作者": ["某人"], "書櫃": ["小說", "長篇"], "集數": [3]}}
  ]
}
```

- `version`：格式版本，目前是 2；第 1 版也讀得懂（下面的對照）。比 Zen 認得的新（> 2）、或整份格式錯誤時，Zen 當作沒有書目（只用檔名列書）。
- `fields`：欄位依這個順序顯示。沒有內建欄位，書名、作者、書櫃都是使用者自己定義的欄位。
  - `name`：欄位名稱，不重複。
  - `type`：`text`（單一文字，預設）、`number`（單一數字，排序照大小，值寫成 JSON 數字）、`tag`（標籤：可以有好幾個文字值）。
    `text`、`number` 最多一個值。
  - `show`：書庫一列怎麼顯示。`title` 當書名（大字，有好幾個時用第一個有值的），`detail` 是書名下面的小字
    （依欄位順序以「　·　」分隔，最後加格式 `EPUB`／`PDF`），`none`（預設）不顯示，但仍可排序、篩選。
    一個欄位有多個值時以「、」接起來。
  - `filter`：能不能用來篩選（預設 `true`，三種型別都可以開或關）。`false` 的欄位（書名、ISBN 這種每本都不同的）不列在篩選裡，設定裡留著的條件也不算；仍可排序、顯示。
- `books`：每本書一筆。
  - `id`：識別碼（上一節）。Zen 先用識別碼對到書檔，對不到再用 `file`。
  - `file`：相對於 `books/`、以「/」分隔的路徑。
  - `added`：加入書庫的時間（Unix 秒），「加入時間」排序用；沒寫時是 0。
  - `values`：欄位名稱對到值的陣列（單一值的欄位也是陣列）。沒有值的欄位不寫。
- 第 1 版的欄位沒有 `tag`，用 `multiple`（預設 `false`）表示能不能有好幾個值。讀進來時這樣對應（`filter`、`show` 原樣）：

  | 第 1 版 | 第 2 版 |
  |---|---|
  | `text` + `multiple: false` | `text` |
  | `text` + `multiple: true` | `tag` |
  | `number` + `multiple: false` | `number` |
  | `number` + `multiple: true` | `tag`（每個數字值照 Zen 顯示的寫法變成文字，例如 `3`、`2.5`） |

  Zen 不寫書目；Zen Management 一律寫第 2 版。
- `books/` 裡有、書目裡沒有的書照樣列出：書名用檔名（去掉資料夾與副檔名），加入時間用檔案的修改時間。
  書目裡有、`books/` 裡找不到的書不列。

## setlist.json

```json
{
  "version": 2,
  "concerts": [
    {"name": "第一場", "sections": [
      {"name": "上半場", "books": [{"id": "0123456789abcdef", "file": "樂譜/某首.pdf"}]},
      {"name": "下半場", "books": []}
    ]}
  ]
}
```

- `version`：目前是 2；比 Zen 認得的新、或格式錯誤時當作空的清單。
- `concerts`：場次，依顯示順序；`sections` 是場次裡的節，依順序；節的 `name` 可以是空的。`books` 依曲序，同一本可以出現多次。
- 第 1 版是 `{"version": 1, "sections": [{"name", "books"}]}`：每個 `sections` 是一個場次，讀進來當作只有一個沒有名稱的節。
  每場都只有一個沒有名稱的節時，Zen Management 照舊寫第 1 版（Zen 0.1.16 也讀得到）；第 2 版要 Zen 0.1.17 以上。
- 只有一個沒有名稱的節時首頁不列節標題；多節時沒有名稱的節顯示「第 n 節」。翻頁接曲在同一場裡跨節照接。
- 每首先用 `id`（識別碼）對書檔，對不到再用 `file`（相對於 `books/`）；都找不到的不列。
- Zen Management 移除或換掉書檔時要一起改這份清單。

## settings.toml

鍵名是 kebab-case；沒寫的鍵用預設值，不認得的鍵略過。整份格式錯誤時全部用預設值，原檔改名成 `settings.toml.bad` 留著（下一次再錯會蓋掉上一份），改好後改回原名即可。
Zen 存檔時整份重新產生（註解與不認得的鍵不會留下）。

| 鍵 | 預設 | 說明 |
|---|---|---|
| `font-size` | `44.0` | EPUB 內文字級（像素，300 DPI）；顯示調整提供 32～64 |
| `line-height` | `1.6` | 行高（字級的倍數）：同一段自動換行的行與行；顯示調整提供 1.2～2.4 |
| `paragraph-spacing` | `0.0` | 段距（字級的倍數）：換行符（段落結尾、`<br>`）之後、下一行之前多空的距離，頁首不加；標題與保留原樣的文字（`<pre>`）不加；顯示調整提供 0～1.5 |
| `vertical` | `false` | EPUB 直排：由上往下、由右往左，點左邊、往右滑是下一頁（翻頁鍵不變） |
| `margin` | `80` | EPUB 與頁尾四周的留白（像素）；顯示調整提供 40～160 |
| `pen-width` | `4.0` | 手寫筆的粗細（像素） |
| `full-refresh-every` | `8` | 翻幾頁做一次全畫面重刷（0 不做）；顯示調整提供 0、4、8、12、20 |
| `mono-text` | `false` | EPUB 沒有圖片的頁只用黑白：翻頁改用較快的更新（DU），驅動時間短、殘影多一些；顯示調整的「文字灰階」切換 |
| `view` | `"library"` | 首頁列什麼：`library` 整個書庫、`setlist` 演出清單（先列場次，點進去照節與曲序列書，排序與篩選不算）；主選單的「演出清單」切換 |
| `rotation` | `0` | 螢幕方向：0 直式，1～3 順時針轉 90 度的倍數 |
| `tabs` | `["contents", "bookmarks", "display", "light", "rotate", "jumps"]` | 閱讀時下方分頁列的按鈕，由左到右，最多 6 個：`contents` 目錄、`bookmarks` 書籤清單、`display` 顯示調整、`light` 燈光調整、`rotate` 旋轉（順時針 90 度）、`flip` 翻轉（180 度）、`jumps` 跳轉標記清單。不認得的與重複的略過，一個都沒有時用預設 |
| `sleep-after` | `10` | 多久沒操作（觸控、筆、按鍵）自動休眠，分鐘；0 不自動休眠。問要不要連線到電腦時不睡 |
| `power-saving` | `false` | 省電模式：閱讀時不預先準備（PDF 不在背景畫下一頁、EPUB 不先排下一章），翻到才做。主選單的「省電模式」切換 |
| `standby-after` | `0` | 停手幾秒後淺睡（畫面、前光不動，一碰就醒），秒；0 不淺睡。手寫模式、電源鍵按著、接著電源、背景畫頁中不睡 |
| `power-off-after` | `24` | 休眠後多久沒人叫醒就關機，小時；0 不關機。沒人叫醒的醒來、醒著又自動休眠都接著算，使用者叫醒或有輸入才重新算 |
| `light-off-after` | `0` | 多久沒操作先關前光，分鐘；0 不關。只關燈不改 `[light]`，一有輸入或醒來就照設定開回來；比 `sleep-after` 長就等於不關。問要不要連線到電腦時不關 |
| `[light]` `on`、`brightness`、`warmth` | `true`、`30`、`3` | 前光：亮度 0～100、色溫 0～10（0 最冷） |
| `[sort]` `by` | `"recent"` | 書庫排序：`recent`（最近閱讀）、`added`（加入時間）、`file`（檔名）、`field`（自訂欄位） |
| `[sort]` `field` | `""` | `by = "field"` 時的欄位名稱 |
| `[sort]` `descending` | `false` | 反過來排；沒有值的書不論正反都在最後 |
| `[filter]` `"欄位" = ["值", …]` | 空 | 只列出符合的書：同一個欄位列的值符合任一個就算（OR），列出的每個欄位都要符合（AND）；數字照 Zen 顯示的寫法比對。空字串 `""` 是「未設定」：這個欄位沒有值的書（例如 `"系列" = ["", "長篇"]` 是沒有系列或系列是「長篇」）；篩選畫面在每個欄位的選項最前面列「（未設定）」附本數，沒有書缺值時不列。沒有欄位時不篩選。舊版的 `field = "欄位"`、`value = "值"` 也讀得懂（存回時改成新格式） |

舊版的 `sort = "recent"`（字串）也讀得懂：`title`、`author` 變成依「書名」「作者」欄位排序。

### 設定的 schema 與 layout

跟程式一起裝在 `.adds/zen/`。Zen 自己不讀，是給 Zen Management 的：它照 schema 檢查與寫值、照 layout 排設定頁，不自己寫死鍵與選項。
兩份的 `version` 只在既有寫法的意思改變時才升；加鍵、加欄位不升，Zen Management 略過不認得的欄位。

`settings-schema.toml`：由 `src/data/settings/schema.rs` 的 `KEYS` 與 `Settings::default()` 產生，測試比對。

```toml
version = 1
managed = ["filter"]      # Zen 自己管的表格：Zen Management 不列、不改，也不算不認得

[[key]]
name = "font-size"        # 以「.」分隔表格，例如 light.brightness
type = "float"            # float、integer（min、max）、bool、choice（choices）、text、list（choices、max-items）
min = 16.0
max = 160.0
default = 44.0            # Zen 沒寫這個鍵時用的值
```

`list` 是依序挑幾個、不重複，存成陣列（例如 `tabs`）。Zen Management 遇到不認得的 `type` 只列出原始值、可以移除，不能改。

`settings-layout.toml`：手寫，測試檢查每個鍵都在 schema、控制項合乎型別、選項的值在範圍內，且跟 Zen 畫面上的選項（`FONT_SIZES` 等、分頁列的文字）一致。

```toml
version = 1

[[section]]
title = "閱讀排版"
caption = "只影響 EPUB。"

[[section.item]]
key = "font-size"
label = "字級"
help = "內文的字有多大"   # 可省略
control = "select"
options = [{ value = 32.0, label = "32 px" }, { value = 44.0, label = "44 px" }]
```

`control`：`switch`（bool）、`select`（float、integer、choice；`options`）、`stepper`（float、integer；`step`、`unit`）、
`field`（text；書庫的自訂欄位）、`text`（text）、`order`（list；`options` 是每個值的文字）。
schema 有、layout 沒列的鍵，或 layout 的 `control` 不認得時，Zen Management 照型別挑預設的控制項，放在「其他」。

## progress/&lt;識別碼&gt;.json

```json
{"position": {"type": "text", "chapter": 1, "offset": 532}, "fraction": 0.41, "opened": 1800000000, "finished": false,
 "bookmarks": [{"type": "page", "page": 3}],
 "jumps": [{"from": {"type": "page", "page": 4}, "to": {"type": "page", "page": 1}, "name": "反覆"}]}
```

- 位置（`position`、`bookmarks` 的每一項、`from`、`to`）是 `{"type": "page", "page": n}`（PDF，從 0 開始）或 `{"type": "text", "chapter": c, "offset": o}`
  （EPUB：spine 第 `c` 份文件、排版前文字的第 `o` 個字元），所以換字級後仍停在同一段。
- `position`：上次讀到的位置；沒有時從頭開始。
- `fraction`：讀到全書的比例（0～1），給書庫顯示；`opened`：最後一次打開的時間（Unix 秒）；`finished`：讀完了沒。
- `bookmarks`：書籤，依位置排序。
- `jumps`：跳轉標記，在 `from` 那頁的頁尾顯示 `name` 按鈕，點了跳到 `to`。
- 每個鍵都可以省略，用預設值（沒有、0、`false`、空陣列）。

## ink/&lt;識別碼&gt;.json

```json
{"pages": {"0": [{"width": 0.0028, "points": [[0.21, 0.47], [0.22, 0.47]]}]}}
```

`pages` 的鍵是頁碼（從 0 開始，JSON 物件的鍵所以是字串），值是那頁的筆畫。`width` 是頁寬的比例，
`points` 的 `[x, y]` 分別是頁寬、頁高的比例，換方向或縮放後仍在原處。橡皮擦碰到的筆畫整筆刪掉，沒有筆畫的頁不留。
