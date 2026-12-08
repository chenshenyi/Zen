# CLAUDE.md

Zen 是 Kobo Sage 專用的電子書閱讀器，Rust 寫、MIT 授權。從 Kobo 的 NickelMenu 啟動、取代原廠閱讀介面；
讀 EPUB（自己的排版引擎）與 PDF（hayro），PDF 可用手寫筆畫線。整個程式是純 Rust、靜態連結（`armv7-unknown-linux-musleabihf`），
裝置上不需要任何 `.so`。同一套畫面在 Mac 上由模擬器（`zen-sim`）照操作腳本跑、輸出 PNG。

## 授權與來源（最重要）

- **Zen 不含任何其他閱讀器的原始碼**，尤其是 AGPL 的 Plato 與 MuPDF：不複製、不逐行翻譯、寫程式時不開它們的原始碼對照。
  可以參考的只有介面事實（ioctl 編號與結構、sysfs 路徑、事件代碼），寫在 `docs/hardware.md`，用自己的話記。
- 依賴只收寬鬆授權（`.config/deny.toml`，沒有 GPL／LGPL／AGPL）；字型 Iansui 是 SIL OFL，授權檔跟著字型一起發佈。
- 圖示（`assets/icons/`）與截圖（`docs/screenshots/`）都是這個專案自己畫、用合成的書產生的。

## 文件分工

- `README.md` 只寫給使用者：功能、安裝、用法、已知限制。
- `docs/development.md`：環境、mise 任務、模擬器與操作腳本、程式結構。
- `docs/hardware.md`：Kobo Sage 的介面事實。`docs/formats.md`：Zen 存在裝置上的檔案格式（設定、書庫、閱讀進度、筆跡）。
- 改了行為就改對應的文件。

## 工作方式

- 從最新的 `master` 開分支、一個主題一支 PR（有 remote 之後）；commit 分主題，訊息寫清楚「為什麼」，尤其是實機測出來的行為。
- 推之前跑 `mise run check`，必須全過（格式、LFS 大檔、密鑰、資料夾規模、Mac 與 Kobo 兩個目標的 clippy、測試、cargo-deny、cargo-machete）。
- 改到畫面時用 `mise run sim` 或 `mise run screenshots` 實際看過截圖。
- `mise install` 會把 git hooks 指到 `.config/git/hooks`：commit 前擋下沒走 Git LFS 的大檔與密鑰，push 時上傳 LFS 物件。

## 硬規則

1. **一律 `mise run <task>`**（`mise tasks` 列出全部，設定在 `.config/mise/config.toml`）。
2. **根目錄保持乾淨**：工具設定放 `.config/`、Claude 相關放 `.claude/`、字型與圖示放 `assets/`、建置腳本放 `packaging/`、文件放 `docs/`；細節見 `.claude/rules/repo/folders.md`。
3. **資料夾項目數**：檔案與子資料夾分開算，超過 5 個考慮再分一層、超過 12 個一定要拆；`.rs` 檔不超過 400 行（`mise run tree`）。
4. **Lint 只能更嚴**：`Cargo.toml` 的 `[lints]` 與 `.config/clippy.toml` 不放寬；例外用最小範圍的 `#[expect(..., reason = "...")]`，不寫 `#[allow]`。
5. **本機資訊不進 git**（`.claude/rules/repo/local-knowledge.md`）；測試資料、截圖一律合成。
6. **二進位素材走 Git LFS**（`.gitattributes`）；SVG 是文字，照一般檔案。
7. **畫面邏輯不分裝置與模擬器**：`zen` 與 `zen-sim` 跑同一個 `app::App`，差別只在 `Platform`（顯示、輸入、前光、電池、休眠）。

## 裝置的規則

1. 只寫 Zen 自己的資料目錄（`/mnt/onboard/.adds/zen/`）與使用者明確要求的書檔操作；不改 Kobo 的 `KoboReader.sqlite`、`.kobo/` 與韌體擁有的目錄。
2. 寫檔一律經 `storage::write_atomically`（同目錄暫存檔、fsync、rename）：FAT 上斷電或拔線不會留下半個檔案。
3. 驅動與 sysfs 的寫入失敗只記錄、不讓程式結束；畫面上提示。
