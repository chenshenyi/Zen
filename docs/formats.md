# Zen 存在 Kobo 上的檔案

全部在 Zen 自己的資料夾 `/mnt/onboard/.adds/zen/`（執行檔旁邊），不寫 Kobo 的資料庫或 `.kobo/`。
寫入一律經 `base::storage::write_atomically`：同一個資料夾寫暫存檔、fsync、rename 取代。
讀不懂的檔案當作沒有（用預設值），不讓程式停下來。

| 檔案 | 內容 |
|---|---|
| `settings.toml` | 設定（下表） |
| `library.json` | 書的清單（掃描結果的快取） |
| `progress/<識別碼>.json` | 每本書的閱讀進度與書籤 |
| `ink/<識別碼>.json` | 每本 PDF 的筆跡 |
| `zen.log` | 這次執行的紀錄（`zen.sh` 寫）；上一次的改名成 `zen.log.old` |
| `.reboot` | Zen 結束時要重新開機才會有；`zen.sh` 看到後刪掉並重新開機 |

## 書的識別碼

檔案大小（8 位元組、little-endian）接著檔案開頭最多 64 KiB，算 64 位元 FNV-1a，寫成 16 個小寫十六進位字元。
只讀開頭，大的 PDF 也很快；書改名或搬資料夾後，進度與筆跡仍對得上。

## settings.toml

鍵名是 kebab-case；沒寫的鍵用預設值。視窗上能改的只有字級、前光、排序與方向，其他的直接改這個檔。

| 鍵 | 預設 | 說明 |
|---|---|---|
| `library` | `"/mnt/onboard"` | 找書的資料夾（含子資料夾，以 `.` 開頭的略過） |
| `font-size` | `44.0` | EPUB 內文字級（像素，300 DPI）；選單提供 32～64 |
| `line-height` | `1.6` | 行高（字級的倍數） |
| `margin` | `80` | EPUB 與頁尾四周的留白（像素） |
| `pen-width` | `4.0` | 手寫筆的粗細（像素） |
| `full-refresh-every` | `8` | 翻幾頁做一次全畫面重刷（0 不做） |
| `sort` | `"recent"` | 書庫排序：`recent`、`title`、`author`、`added` |
| `rotation` | `0` | 螢幕方向：0 直式，1～3 順時針轉 90 度的倍數 |
| `[light]` `on`、`brightness`、`warmth` | `true`、`30`、`3` | 前光：亮度 0～100、色溫 0～10（0 最冷） |

## library.json

陣列，每本書一個物件：`id`（識別碼）、`path`（相對於書庫資料夾、以 `/` 分隔）、`kind`（`epub`／`pdf`）、
`title`、`author`、`size`、`modified`（檔案修改時間）、`added`（第一次出現在書庫的時間）；時間都是 Unix 秒。
啟動時對照書庫資料夾更新：大小與修改時間沒變的書不重新讀書籍資料。

## progress/&lt;識別碼&gt;.json

```json
{"position": {"type": "text", "chapter": 1, "offset": 532}, "fraction": 0.41, "opened": 1800000000, "finished": false,
 "bookmarks": [{"type": "page", "page": 3}]}
```

- 位置是 `{"type": "page", "page": n}`（PDF，從 0 開始）或 `{"type": "text", "chapter": c, "offset": o}`
  （EPUB：書脊第 `c` 份文件、排版前文字的第 `o` 個字元），所以換字級後仍停在同一段。
- `fraction` 是讀到全書的比例，給書庫顯示；`opened` 是最後一次打開的時間。

## ink/&lt;識別碼&gt;.json

```json
{"pages": {"0": [{"width": 0.0028, "points": [[0.21, 0.47], [0.22, 0.47]]}]}}
```

頁（從 0 開始）對應到筆畫；粗細與座標都是頁面寬、高的比例，換方向或縮放後仍在原處。
橡皮擦碰到的筆畫整筆刪掉。
