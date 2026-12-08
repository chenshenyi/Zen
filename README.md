# Zen

Kobo Sage 專用的電子書閱讀器。從 Kobo 的 NickelMenu 啟動，取代原廠的閱讀介面：

- 書庫：列出 Kobo 上的 EPUB 與 PDF，依最近閱讀、書名、作者或加入時間排序，顯示閱讀進度。
- EPUB：自己的排版引擎，繁體中文優先；可調字級、行高與留白，有目錄與書籤。
- PDF：純 Rust 的 [hayro](https://github.com/LaurenzV/hayro) 轉點陣，預先準備下一頁；可用 Kobo Stylus 在頁面上畫線，粗細可調。
- 前光亮度與色溫、螢幕旋轉、休眠、重新開機、回到 Kobo 原廠介面。

整個程式是純 Rust、靜態連結的單一執行檔，Kobo 上不需要任何額外的函式庫。

> 開發中。

## 安裝

需要 [mise](https://mise.jdx.dev) 與 [NickelMenu](https://pgaskin.net/NickelMenu/)。Kobo 以 USB 接上 Mac 後：

```sh
mise install
mise run kobo
```

會編譯、複製到 Kobo 的 `.adds/zen/` 並退出。之後在 Kobo 主畫面的 NickelMenu 選「Zen」。

## 授權

MIT（見 `LICENSE`）。內附的字型 [Iansui（芫荽）](https://github.com/ButTaiwan/iansui) 是 SIL Open Font License 1.1（`assets/fonts/Iansui-OFL.txt`）。
