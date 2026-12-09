# Zen 文字 EPUB（`zen:profile` = `text 1`）

純文字的書（Zen Management 從 txt 匯入的小說等）寫成符合這份規格的 EPUB 3。
它仍是標準的 EPUB，calibre、Kobo 原廠閱讀器與其他閱讀器都能開；多加的限制讓 Zen 開書快、能直接從中間開始讀：

- 每章切成約 8KB 的小檔，開書只讀、只排目前位置所在的那一個；
- 文字檔不壓縮，讀一個小檔就是 seek 加讀取，不花解壓的時間；
- 每個小檔的字數記在 OPF 裡，不讀內文就能換算位置與百分比；
- 標記只有標題與段落，解析快，字數照 Zen 的算法事先算好。

用「必須」寫的是產生端（Zen Management）一定要遵守的規則；Zen 讀到 `zen:profile` 不是 `text 1` 的 EPUB 時，當一般 EPUB 讀。

## 1. 容器（ZIP）

- 第一個項目必須是 `mimetype`，內容是 `application/epub+zip`（沒有換行），不壓縮、沒有 extra field（OCF 的規定）。
- **所有項目都必須不壓縮**（method 0，stored）。
- 不用 data descriptor（general purpose flag 第 3 位元為 0），本地檔頭就有正確的大小與 CRC-32。
- 不用 ZIP64、不加密，沒有 `META-INF/encryption.xml`、`META-INF/rights.xml`。
- 路徑只用 ASCII，項目依下面的順序寫入（Zen 不依賴順序，順序只是讓檔案好檢查）：

| 路徑 | 內容 |
|---|---|
| `mimetype` | 見上 |
| `META-INF/container.xml` | 指向 `OEBPS/content.opf` |
| `OEBPS/content.opf` | 套件文件（第 2 節） |
| `OEBPS/nav.xhtml` | 目錄（第 4 節） |
| `OEBPS/text/c0001-01.xhtml` … | 文字檔，依閱讀順序（第 3 節） |

文字檔命名 `c<章，4 位數>-<章內第幾個，2 位數以上>.xhtml`，例如第 12 章的第 3 個小檔是 `c0012-03.xhtml`。

## 2. 套件文件（`content.opf`）

```xml
<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id" xml:lang="zh-Hant"
         prefix="zen: https://github.com/chenshenyi/Zen/blob/master/docs/epub.md#">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="id">urn:uuid:0f8fad5b-d9cb-469f-a165-70867728950e</dc:identifier>
    <dc:title>某本書</dc:title>
    <dc:language>zh-Hant</dc:language>
    <dc:creator>某人</dc:creator>
    <meta property="dcterms:modified">2026-12-08T09:30:00Z</meta>
    <meta property="zen:profile">text 1</meta>
    <meta property="zen:splitter">1</meta>
    <meta property="zen:chars">1830442</meta>
    <meta refines="#c0001-01" property="zen:chars">2702</meta>
    <meta refines="#c0001-02" property="zen:chars">2731</meta>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="c0001-01" href="text/c0001-01.xhtml" media-type="application/xhtml+xml"/>
    <item id="c0001-02" href="text/c0001-02.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine>
    <itemref idref="c0001-01"/>
    <itemref idref="c0001-02"/>
  </spine>
</package>
```

- `dc:identifier`：每次產生一個新的 UUID。Zen 不用它辨認書（Zen 用檔案內容算識別碼），只為了符合 EPUB。
- `dc:creator` 可以沒有，可以有好幾個。
- `zen:profile`：固定 `text 1`；規格有不相容的修改時改版號。
- `zen:splitter`：從 txt 切章節用的規則版本（第 6 節），之後規則改進時用來找出用舊規則切的書。
- `zen:chars`：沒有 `refines` 的是全書字數；`refines` 指到 manifest 項目的是那個小檔的字數（算法見第 3 節）。
  每個 spine 裡的項目都必須有，全書字數必須等於各小檔的和。
- manifest 的 `id` 跟檔名（不含副檔名）相同；spine 裡每一項都是 linear（不寫 `linear` 屬性）。
- 沒有封面、CSS、字型、圖片。

## 3. 文字檔

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="zh-Hant" lang="zh-Hant">
<head><title>第一章 開始</title></head>
<body>
<h1>第一章 開始</h1>
<p>第一段。</p>
<p>第二段。</p>
</body>
</html>
```

- `<body>` 裡只有 `<h1>` 與 `<p>`，沒有屬性、沒有其他元素（沒有 `<br>`、`<span>`、空的 `<p>`）。
- 每章的第一個小檔以一個 `<h1>`（章名）開頭；同一章後面的小檔沒有 `<h1>`。`<title>` 都寫章名。
- 文字必須已經是「收合好的」樣子（等於 Zen 的 `document::epub::content` 收合後的結果，字數才對得上）：
  - 頭尾沒有空白；
  - 沒有 tab、換行、歸位等控制字元，只有一般的空格（U+0020），而且不連續；
  - 兩個中日韓字元（U+2E80～U+9FFF、U+F900～U+FAFF、U+FF00～U+FFEF、U+20000～U+3FFFF）之間沒有空格。
  - 全形空白（U+3000）不是 ASCII 空白，會保留；產生端在段首、段尾去掉它（Zen 排版時自己縮排）。
- 只跳脫 `&`、`<`、`>`（寫成 `&amp;`、`&lt;`、`&gt;`），不用其他實體。
- **字數**：每個 `<h1>`、`<p>` 的文字字元數（Unicode scalar value，跳脫還原後）加 1，全部加總。
  這跟 Zen 記進度用的「章內第幾個字元」同一套算法，所以位置可以不讀內文就換算。
- **大小**：每個小檔的段落文字（UTF-8，不含標記）盡量裝到 8192 位元組，只在段落之間切；
  單一段落超過時自己一個檔。章的最後一個小檔可以很小。

## 4. 目錄（`nav.xhtml`）

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" xml:lang="zh-Hant" lang="zh-Hant">
<head><title>目錄</title></head>
<body>
<nav epub:type="toc"><ol>
<li><a href="text/c0001-01.xhtml">第一章 開始</a></li>
<li><a href="text/c0002-01.xhtml">第二章 出發</a></li>
</ol></nav>
</body>
</html>
```

一層，每章一項，指到那章的第一個小檔，不帶 `#` 錨點。**目錄沒指到的小檔就是前一個小檔的延續**（Zen 接著排，不換頁）。

## 5. Zen 怎麼讀

讀到 `zen:profile` 是 `text 1` 的書時：

- 開書：讀 ZIP 的中央目錄、`container.xml`、`content.opf`、`nav.xhtml`，不讀整個檔。
- 位置照舊是 `{"type": "text", "chapter": c, "offset": o}`：`c` 是 spine 的第幾項（小檔），`o` 是小檔內第幾個字元。
- 排版以「章」為單位：目錄指到的小檔加上後面目錄沒指到的小檔接起來一起排，同一章接著排、不換頁；
  開書或跳到某處時讀位置所在那一章的全部小檔（一章通常只有幾個 8 KB 的檔）。
  只讀一個小檔、從段落中間開始排的快速開書還沒做。
- 百分比：用 `zen:chars` 換算（前面各檔的字數加上這一章內的位置），不必解開別章。
- 目錄頁的章節就是 `nav.xhtml` 的項目。

不是這份規格的 EPUB 照一般 EPUB 讀；沒有 `zen:chars` 時用小檔解開後的大小估算。

## 6. 從 txt 切章節（`zen:splitter` = `2`）

Zen Management 匯入 txt 的步驟：

1. 判斷編碼（UTF-8，可帶 BOM；GB18030；Big5），轉成 UTF-8；需要時用 OpenCC（`s2twp`）轉成繁體。
2. 換行統一成 `\n`，每行照第 3 節收合；收合後是空的行去掉。剩下的每一行是一段。
3. 章名：收合後不超過 40 字。判斷前先拿掉頭尾的裝飾（`【】〔〕［］《》〈〉◆●■★☆※＊#=－—_~` 與空白）與開頭的 `正文`，
   剩下的叫核心；有 `。`，或以 `，；、…` 結尾的不是章名（`第N章` 的例外見下）；詞與英文的章名另外不能有 `，`。
   - 一定算：
     - `第` + 數字（`〇零一二三四五六七八九十百千萬兩`、半形或全形阿拉伯數字）+ `章節回卷集部篇話幕折則冊` 之一，
       數字前後可以有空白、後面可以接章名；但單位跟下一個字組成 `回合`、`回來`、`回去`、`回到`、`部分`、`節課`、`集合`、`章程`、`冊子` 時不算；
     - `卷` + 數字，或 `上`／`中`／`下` + `卷`／`部`／`篇`（後面沒有字，或接空白、`：`、`、` 這類分隔）；
     - `序章`、`序言`、`序幕`、`序曲`、`序`、`楔子`、`引子`、`引言`、`前言`、`尾聲`、`後記`、`終章`、`終幕`、`番外`、`外傳`、`完結感言`，
       後面沒有字，或接分隔、數字、`篇`（`後記得…`、`序列…` 不算）；
     - 英文（不分大小寫）：`Chapter`／`Part`／`Book`／`Volume` + 空白 + 數字（阿拉伯數字、`one`～`twenty`、羅馬數字），
       `Ch.` + 數字，或 `Prologue`／`Epilogue`／`Interlude` 開頭（後面不接字母）。
   - 像句子的 `第N章…`（有 `。`，或以 `，；、…` 結尾，例如「第164章你小子挺有心機啊。」）：編號是前一個同單位章名的下一號時才算
     （夾在第 163、164 章之間的「第十部隊不愧是精銳。」不算）。
   - 黏在內文後面的章名（txt 少了換行：「…才能共第2章人類代購」）：行中間的 `第N章…` 編號是前一個同單位章名的下一號、
     後面不超過 40 字、不以 `，、；：` 結尾時，從 `第` 切開，前面是一段內文、後面是章名。
   - 編號式：`一、標題`、`1. Title`、`（一）`、只有數字的一行（不超過 30 字；`1.5` 這種不算）。單獨看容易撞到內文的條列，
     整本至少 3 個、其中至少三分之二連號（下一個是上一個加一，或從 1 重新開始），而且至少是上面「一定算」的兩倍時才都算章名。
   - 版本 `1` 只認 `第`＋數字＋`章節回卷集部篇話`、`序章` 等詞開頭、`Chapter`／`CHAPTER` + 阿拉伯數字。
4. 第一個章名之前有文字時，那些文字是一章，章名是 `開頭`。整本都沒有章名時，每 10 個小檔算一章，章名是 `第 1 部分`、`第 2 部分`…。
5. 章名後面緊接著另一個章名（例如「第一卷」後面就是「第一章」）時，前一個自己是一章，只有標題。
6. 每章照第 3 節切成小檔。

## 7. 重新切章節

重新切時，原本就是章名（`h1`～`h6`）的行照上面的規則重新判斷，另外：認不出來但不像內文的留著；`第N章` 編號接得上的可以長到 80 字
（舊的切法有時把章名和第一段黏在一起）；原本已經有章名的書不加編號式的章名。

規則改版後重新產生同一本書時，檔案內容會變，Zen 的識別碼也會換。Zen Management 要一起搬閱讀進度：

- 舊位置換成全書第幾個字元（前面各小檔的 `zen:chars` 加上 `o`），再用新檔的 `zen:chars` 換回 `{c, o}`；
  內文沒變時位置不會偏。書籤照同樣方法換算。
- 寫到 `progress/<新識別碼>.json`，舊的留著不刪；書目（`library.json`）的那一筆換成新識別碼與新檔名，欄位的值不變。

## 8. 產生後的檢查

Zen Management 寫好檔案後、放進 Kobo 前必須確認：

- ZIP 讀得回來，所有項目都是 stored、`mimetype` 在第一個；
- 每個 spine 項目都解析得到，用 Zen 的收合規則算出的字數等於 `zen:chars`，全書字數等於各小檔的和；
- 目錄的每一項都指到存在的小檔，而且是某章的第一個小檔。
