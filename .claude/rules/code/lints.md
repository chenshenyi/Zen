---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
---

# Lint 例外與錯誤處理

- 正式程式碼不能 panic：不用 `unwrap`、`expect`、`panic!`、`todo!`、`unimplemented!`、`unreachable!`、索引 `[]` 與字串切片；
  用 `?`、`Option`／`Result` 的組合子與 `get()`，每種失敗都是錯誤型別的一個情況（見 `rust.md` 的錯誤模型）。
- 測試可以用 `unwrap`／`expect`／`panic!`／索引（`.config/clippy.toml` 只對測試放寬）。
- **不寫 `#[allow(...)]`**；真的需要例外時，在最小範圍（單一 item，不放 crate 層級）用 `#[expect(lint, reason = "...")]`。
  lint 不再觸發時 `expect` 本身會報錯，那時就把它拿掉。
  - `unsafe` 只在裝置驅動（`src/device/`）的 ioctl、mmap 與讀寫原始記憶體的函式上 `#[expect(unsafe_code, reason = "...")]`，每個 `unsafe` 區塊前寫 `// SAFETY:` 說明前提。
- 輸出只在兩個執行檔的 `main`（錯誤訊息印到 stderr；裝置上由啟動腳本導到 `info.log`），用 `#[expect]` 放行。
- **不放寬 `Cargo.toml` 的 `[lints]` 與 `.config/clippy.toml`**；要放寬先說明理由並跟使用者確認。
  目前刻意沒開的只有：`unreachable_pub`（函式庫只給同套件的兩個執行檔用，跟 `clippy::redundant_pub_crate` 互相矛盾）。
- 浮點的乘加用 `numeric::multiply_add`，不用 `mul_add`：Sage 的目標（ARMv7、vfp3）沒有融合乘加指令，`mul_add` 會變成很慢的軟體呼叫。
- `as` 轉換集中在 `numeric`（飽和、捨入方向寫清楚），其他地方用 `From`／`TryFrom` 或 `numeric` 的函式。
- 格式化用 `mise run fmt`（直接跑 `cargo fmt` 不會讀 `.config/rustfmt.toml`）。
