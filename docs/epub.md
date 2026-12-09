# Zen 文字 EPUB（`zen:profile` = `text 1`）

純文字的書（Zen Management 從 txt 匯入的小說等）寫成符合這份規格的 EPUB 3。
它仍是標準 EPUB，calibre、Kobo 原廠閱讀器等都能開；多出的限制讓 Zen 開書快：

- 每章切成約 8 KB 的小檔，開書只讀目前位置所在的那一章；
- 不壓縮，讀小檔就是 seek 加讀取，不必解壓；
- 每個小檔的字數照 Zen 的算法記在 OPF 裡，不讀內文就能換算位置與百分比；
- 標記只有標題與段落，解析快。

「必須」是產生端（Zen Management）一定要遵守的規則。`zen:profile` 不是 `text 1`、或有 spine 項目缺 `zen:chars` 的 EPUB，Zen 當一般 EPUB 讀。

## 1. 容器（ZIP）

- **所有項目都必須不壓縮**（method 0，stored）。
- 第一個項目必須是 `mimetype`，內容是 `application/epub+zip`（不換行），沒有 extra field（OCF 的規定）。
- 不用 data descriptor（general purpose flag 第 3 位元為 0，本地檔頭就有正確的大小與 CRC-32）、ZIP64、加密；
  沒有 `META-INF/encryption.xml`、`META-INF/rights.xml`。
- 路徑只用 ASCII，項目依下表順序寫入（Zen 不依賴順序，只是方便檢查）：

| 路徑 | 內容 |
|---|---|
| `mimetype` | 見上 |
| `META-INF/container.xml` | 指向 `OEBPS/content.opf` |
| `OEBPS/content.opf` | 套件文件（第 2 節） |
| `OEBPS/nav.xhtml` | 目錄（第 4 節） |
| `OEBPS/text/c0001-01.xhtml` … | 文字檔（第 3 節），依閱讀順序 |

文字檔命名 `c<章，4 位數>-<章內序號，2 位數以上>.xhtml`，例如第 12 章第 3 個小檔是 `c0012-03.xhtml`。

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
    <meta property="zen:splitter">2</meta>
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

- `dc:identifier`：每次產生新的 UUID，只為符合 EPUB；Zen 用檔案內容算識別碼。
- `dc:creator`：零到多個。
- `zen:profile`：固定 `text 1`；規格有不相容的修改才改版號。
- `zen:splitter`：切章節規則的版本（第 6 節），規則改版後用來找出用舊規則切的書。
- `zen:chars`：沒有 `refines` 的是全書字數，`refines` 指到 manifest 項目的是那個小檔的字數（算法見第 3 節）。
  每個 spine 項目都必須有，全書字數必須等於各小檔的和。
- manifest 的 `id` 等於檔名去掉副檔名；spine 不寫 `linear` 屬性（全部 linear）。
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

- `<body>` 裡只有不帶屬性的 `<h1>` 與 `<p>`（沒有 `<br>`、`<span>`、空的 `<p>`）。
- 每章第一個小檔以章名的 `<h1>` 開頭，同一章後面的小檔沒有 `<h1>`；`<title>` 都寫章名。
- 文字必須已經收合好，等於 Zen 的 `document::epub::content` 收合後的結果，字數才對得上：
  - 頭尾沒有空白；空白只有不連續的半形空格（U+0020），沒有 tab、換行、歸位等控制字元（Zen 收合時會拿掉控制字元，留著字數就對不上）；
  - 兩個中日韓字元（U+2E80～U+9FFF、U+F900～U+FAFF、U+FF00～U+FFEF、U+20000～U+3FFFF）之間沒有空格；
  - 全形空白（U+3000）Zen 收合時會保留，產生端要去掉段首、段尾的（Zen 排版時自己縮排）。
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

只有一層，每章一項，指到那章第一個小檔，不帶 `#` 錨點。**目錄沒指到的小檔是前一個小檔的延續**（Zen 接著排、不換頁）。

## 5. Zen 怎麼讀

`zen:profile` 是 `text 1`、而且每個 spine 項目都有 `zen:chars` 時：

- 開書：只讀 ZIP 的中央目錄、`container.xml`、`content.opf`、`nav.xhtml`。
- 位置：`{"type": "text", "chapter": c, "offset": o}`，`c` 是 spine 的第幾項（小檔），`o` 是小檔內第幾個字元。
- 排版以章為單位：目錄指到的小檔連同後面目錄沒指到的小檔接著排、不換頁；開書或跳轉時讀那一章的全部小檔。
  只讀一個小檔、從段落中間開始排的快速開書還沒做。
- 百分比：前面各章的 `zen:chars` 加上這一章內的位置，不必解開別章。
- 目錄頁的章節就是 `nav.xhtml` 的項目。

其他 EPUB（含缺任何一個 `zen:chars` 的）照一般 EPUB 讀：每個 spine 項目自己排，百分比用檔案解開後的大小估算。

## 6. 從 txt 切章節（`zen:splitter` = `2`）

Zen Management 匯入 txt 的步驟：

1. 判斷編碼（UTF-8，可帶 BOM；GB18030；Big5），轉成 UTF-8；需要時用 OpenCC（`s2twp`）轉成繁體。
2. 以 `\n`、`\r` 分行，收合後是空的行去掉；剩下的每一行收合後是一段。
3. 從頭到尾逐行認章名（見下）。章名看的是收合前的行（空白合成一個，「序 雨夜」才認得出來），長度看收合後的字數。
4. 第一個章名之前的文字自己一章，章名是 `開頭`。整本沒有章名時每 10 個小檔算一章，章名是 `第 1 部分`、`第 2 部分`…。
5. 章名後面緊接著另一個章名（例如「第一卷」後面就是「第一章」）時，前一個自己一章，只有標題。
6. 每章照第 3 節切成小檔。

### 認章名

每行先拿掉頭尾的裝飾（`【】〔〕［］[]《》〈〉<>◆◇●○■□★☆※＊*#=＝－—_~～` 與空白）與開頭的 `正文`、`VIP章節`，剩下的叫**核心**。
數字指 `〇零一二三四五六七八九十百千萬兩`（含簡體）與半形、全形阿拉伯數字。

| 種類 | 條件（都要收合後不超過 40 字） | 不算的 |
| --- | --- | --- |
| `第N章` | `第` + 數字 + `章節回卷集部篇話幕折則冊` 之一，數字前後可有空白，後面可接章名 | 單位與下一字成詞：`回合`、`回來`、`回去`、`回到`、`部分`、`節課`、`集合`、`章程`、`冊子`、`篇章`；核心有 `。` 或以 `，；、…` 結尾 |
| 卷 | `卷` + 數字；`上`／`中`／`下` + `卷`／`部`／`篇`，後面沒字或接分隔 | 同上的句子標點 |
| 詞 | `序章`、`序言`、`序幕`、`序曲`、`序`、`楔子`、`引子`、`引言`、`前言`、`尾聲`、`後記`、`終章`、`終幕`、`番外`、`外傳`、`完結感言`，後面沒字或接分隔、數字、`篇` | `後記得…`、`序列…`；核心有 `。`、`，`，或以 `；、…` 結尾 |
| 英文 | 不分大小寫：`Chapter`／`Part`／`Book`／`Volume` + 空白 + 數字（阿拉伯、`one`～`twenty`、羅馬），`Ch.` + 數字，`Prologue`／`Epilogue`／`Interlude` 後面不接英數 | 同「詞」 |

分隔指空白、`：`、`、`、`·`、`—`、`.`、`（`、`【` 這類。結尾是 `：` 的不擋（「第一章：」常是章名）。

以上不看上下文。下面三種要看前面認到的章名（每種單位各記最後一個編號）：

- **像句子的 `第N章`**：上表因標點不算、但符合 `第` + 數字 + 單位的行，編號是前一個同單位章名的下一號
  （前面還沒有同單位的章名時是 0 或 1）就算。例：第 11 章之後的「第12章原來你早就知道了。」算；
  夾在第 11、12 章之間的「第十部隊不愧是精銳。」不算。
- **黏在內文後面的章名**（txt 少了換行，例如「…天就亮了第3章雨夜」）：行中間的 `第` 開始到行尾不超過 40 字、
  編號是前一個同單位章名的下一號、不以 `，、；：` 結尾時，從 `第` 切開：前面一段內文、後面一個章名。
- **編號式**：`一、標題`、`1. Title`、`（一）`、只有數字的一行；核心不超過 30 字、沒有句子標點，`1.5` 不算。
  容易撞到內文的條列，所以整本同時符合下面三項才全部算章名：至少 3 個；至少三分之二連號（等於前一個加一，或是 1）；
  個數至少是前面已認到的章名的兩倍。

版本 `1` 只認 `第` + 數字 + `章節回卷集部篇話`、`序章` 等詞開頭、`Chapter`／`CHAPTER` + 阿拉伯數字。

## 7. 重新切章節

切章節規則改版後，Zen Management 可以把書庫裡的 EPUB 讀回段落、照第 6 節重新切。跟從 txt 切的差別：

- 舊版自己加的章名（`開頭`、`第 N 部分`）先拿掉。
- 原本是章名（`h1`～`h6`）的行：
  - 像句子的 `第N章` 編號接得上時，可以長到 80 字（舊的切法有時把章名和第一段黏在一起）；
  - 不是 `第N章` 開頭、現在的規則也認不出來的，只要不像內文就留著（收合後「序 雨夜」變成「序雨夜」，現在認不出來）。
    像內文指：超過 40 字、句子的結尾，或 `第三回合` 這類單位成詞的。
- 原本已經有章名的書不加編號式的章名（多半是後記裡的條列）。

重新產生後檔案內容變了，Zen 的識別碼也會換，Zen Management 要一起搬閱讀進度：

- 舊位置換成全書第幾個字元（前面各小檔的 `zen:chars` 加上 `o`），對到同一段在新書的位置，再換回 `{c, o}`；
  段落文字不變，所以位置不會偏，落在被拿掉的章名裡時移到下一段開頭。書籤與跳轉標記照同樣方法換算。
- 寫到 `progress/<新識別碼>.json`，舊的留著不刪；書目（`library.json`）的那一筆換成新識別碼與新檔名，其他欄位不變。

## 8. 產生後的檢查

Zen Management 寫好檔案後、放進 Kobo 前必須確認：

- ZIP 讀得回來，所有項目都是 stored、`mimetype` 在第一個；`zen:profile` 是 `text 1`。
- 每個 spine 項目只有 `<h1>`（只能在開頭）與 `<p>`，段落不是空的、已經收合好；
  字數等於它的 `zen:chars`，全書的 `zen:chars` 等於各小檔的和。
- 目錄的每一項都指到存在的、以 `<h1>` 開頭的小檔（某章的第一個）。
