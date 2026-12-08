---
paths:
  - "**/*.rs"
---

# Rust 守則

## 1. 執行與驗證

- Rust 版本以 `.config/mise/config.toml` 為準，一律經 mise。改完必跑 `mise run check`，必須全過。
- lint 設定在 `Cargo.toml` 的 `[lints]` 與 `.config/clippy.toml`（全部 deny），例外寫法見 `lints.md`。
- 依賴固定在 `Cargo.lock`；新增依賴要寫一行註解說明用途，只收純 Rust、寬鬆授權的套件（沒有 C 函式庫：要能靜態連結到 musl）。

## 2. 錯誤模型

- 純函式不 panic：預期中的失敗回傳 `Result<T, String>`（原因字串，寫清楚是哪個檔案、哪一步）或 `Option`。
- 執行期的失敗（讀不到書、驅動寫入失敗）變成畫面上的提示，不讓閱讀器結束；只有啟動時拿不到螢幕才結束。

## 3. 結構

- functional core, imperative shell：排版、分頁、手勢判斷、書庫排序是純函式，有測試；I/O 與驅動在外層。
- 畫面（`Screen`）只依 `Context` 與自己的狀態畫出整個畫面；`App` 比對前後兩張畫布，只送變更的範圍給螢幕。
- 慢的工作（PDF 頁面轉點陣、EPUB 分頁）可以在背景執行緒預先做，結果經通道回主執行緒。

## 4. 型別與命名

- 字串常數、尺寸、時間不留 magic value：用 `const`，成組的值用 `enum`（附 `label()`）。
- 名稱寫全名，不用 `a`、`v`、`tmp` 這類縮寫。註解、文件、畫面文字用繁體中文，只描述目前行為與原因。
- 尺寸以像素為單位（螢幕 300 DPI）；要用公釐的地方寫清楚換算。

## 5. 效能

- 裝置是 ARMv7：熱迴圈避免配置、避免 `mul_add`（見 `lints.md`），用 `numeric` 的整數運算。
- 字形與圖示的點陣都有快取；PDF 頁面與 EPUB 分頁結果快取並預先準備下一頁。
- 改到熱路徑時，在模擬器或 `cargo test --release` 量時間再比較，數字寫進 commit 訊息。

## 6. 測試

- 單元測試寫在各模組的 `#[cfg(test)] mod tests`，測純函式；需要檔案系統用 `tempfile::tempdir()`。
- 測試資料一律合成（書名、作者、內文）；EPUB／PDF 測試檔在測試裡產生或放 `tests/fixtures/`（走 LFS）。
