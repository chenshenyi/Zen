# 資料夾與根目錄

- 新增或搬動檔案前，數目標資料夾（檔案與子資料夾分開算）：
  - 任一種超過 5 個：有自然的分組就再分一層。
  - 任一種超過 12 個：一定要拆；只有平行的同類素材（`assets/icons/`、`docs/screenshots/`）可以在 `.config/sloc-guard.toml` 登記例外並寫理由。
- `.rs` 檔不超過 400 行（不含註解、空行）。`mise run tree` 檢查，Claude 每次寫檔或跑指令後 hook 也會跑；超過上限當下就拆。
- 模組一律 `foo/mod.rs`，不用 `foo.rs` 加 `foo/`。
- 根目錄只放工具規定的檔案（`Cargo.toml`、`Cargo.lock`、`build.rs`、`.cargo/`）與 `README.md`、`LICENSE`、`.gitignore`、`.gitattributes`。其他：
  工具設定（mise、rustfmt、clippy、sloc-guard、cargo-deny、git hooks）放 `.config/`，Claude 相關放 `.claude/`，建置與安裝腳本放 `packaging/`，
  字型與圖示放 `assets/`，文件放 `docs/`，CI、issue／PR 範本與 `SECURITY.md` 放 `.github/`。
