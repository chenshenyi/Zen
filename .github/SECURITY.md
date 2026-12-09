# 安全性問題回報

Zen 在 Kobo 上以 root 執行並解析書檔（EPUB、PDF）。下列問題請**私下回報，不要開公開 issue**：

- 惡意的書檔能讓 Zen 讀到書以外的檔案、寫到資料目錄以外的地方，或耗盡記憶體、卡死。
- 可能損壞 Zen 資料目錄以外的 Kobo 資料。

到這個 repo 的 **Security → Report a vulnerability** 送出報告，寫明版本（commit）、重現步驟與影響。
**不要附上有版權的書檔**，請用合成的檔案重現。

個人維護，沒有固定回應時間；只修 `master` 最新版。
