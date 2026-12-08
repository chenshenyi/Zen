# 本機資訊

- 進 git 的檔案（程式、文件、CLAUDE.md、rules）不寫本機的絕對路徑、使用者名稱、帳號、密鑰，或只在某台機器成立的做法。
  例外是這個專案本身的約定：Kobo 的掛載點 `/Volumes/KOBOeReader`、裝置上的 `/mnt/onboard`、安裝位置 `.adds/zen`。
- 需要本機資訊時，在執行當下取得，不寫死、也不在建置時編進執行檔。
- 個人的 mise 覆寫用 gitignored 的 `*.local.toml`，不改共用設定。
- commit 前的 hook 會用 betterleaks 掃描密鑰（`.config/git/betterleaks.toml`）。
- **測試資料一律合成**：真機的書名、作者、序號、帳號、設定檔內容不進 repo（含截圖、PR 描述與 issue）。
