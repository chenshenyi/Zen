---
paths:
  - "**/*.rs"
  - "**/Cargo.toml"
---

# Lint 例外與錯誤處理

- 正式程式碼不 panic：不用 `unwrap`、`expect`、`panic!`、`todo!`、`unimplemented!`、`unreachable!`、索引 `[]` 與字串切片；
  用 `?`、`Option`／`Result` 的組合子與 `get()`（錯誤模型見 `rust.md`）。測試可以用（`.config/clippy.toml` 只對測試放寬）。
- **不寫 `#[allow(...)]`**；需要例外時在最小範圍（單一 item，不放 crate 層級）寫 `#[expect(lint, reason = "...")]`，lint 不再觸發時拿掉。
  - `unsafe` 只用在呼叫 C 介面（ioctl、mmap、libc）的最小函式上，以 `#[expect(unsafe_code, reason = "...")]` 放行，每個 `unsafe` 區塊前寫 `// SAFETY:` 說明前提。
- 錯誤與警告經 `base::log` 寫到 stderr（裝置上由啟動腳本導到 `zen.log`），不用 `println!`／`eprintln!`。
- **不放寬 `Cargo.toml` 的 `[lints]` 與 `.config/clippy.toml`**；要放寬先說明理由並跟使用者確認。
  目前刻意沒開的只有 `unreachable_pub`（跟 `clippy::redundant_pub_crate` 矛盾）。
- 浮點乘加用 `numeric::multiply_add`，不用 `mul_add`：Sage（ARMv7、VFPv3）沒有融合乘加指令，`mul_add` 會變成很慢的軟體呼叫。
- `as` 轉換只寫在 `base::numeric`（寫清楚飽和與捨入方向），其他地方用 `From`／`TryFrom` 或 `numeric` 的函式。
- 格式化用 `mise run fmt`（直接跑 `cargo fmt` 不會讀 `.config/rustfmt.toml`）。
