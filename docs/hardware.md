# Kobo Sage 的硬體介面

Zen 只支援 Kobo Sage（產品代號 `cadmus`、型號 383）。這份文件記錄驅動螢幕、觸控、按鍵、前光、電池與休眠需要的
**介面事實**（裝置路徑、ioctl 編號與結構、sysfs 檔案、事件代碼），也就是 Linux 核心與 Kobo 韌體對外的 ABI；程式在 `src/device/`。

## 螢幕

- 1440×1920 像素、300 DPI、16 階灰階 E Ink。直式時以 Kobo 標誌在下方為正。
- 顯示控制器是 Allwinner 的 sunxi「disp2」，不是 i.MX 的 mxcfb：
  1. 開 `/dev/fb0` 讀 `FBIOGET_VSCREENINFO`（`0x4600`），只用來取得解析度。
  2. 從 `/dev/ion` 配置畫面緩衝區：`ION_IOC_ALLOC`（`_IOWR('I', 0, struct ion_allocation_data)`，heap mask 4＝carveout，
     對齊 4096；結構是 `len`、`align`（size_t）、`heap_id_mask`、`flags`、`handle`（u32／i32），請求碼 `0xC0144900`）
     → `ION_IOC_MAP`（`_IOWR('I', 2, struct ion_fd_data)`）取得可 mmap 的 fd → `mmap`（讀寫、共享）。
     結束時 `munmap`、關 fd、`ION_IOC_FREE`（`_IOWR('I', 1, struct ion_handle_data)`）。
  3. 每次更新對 `/dev/disp` 送 `DISP_EINK_UPDATE2`（`0x0406`，參數是指向 `disp_eink_update2` 結構的指標），
     等待完成用 `DISP_EINK_WAIT_FRAME_SYNC_COMPLETE`（`0x4014`，參數是 frame id）。
- 緩衝區是每像素 1 位元組的灰階（`DISP_FORMAT_8BIT_GRAY` = `0x50`），一列長度等於寬度。
  **旋轉由驅動做**：更新結構的 `rotate` 指向「90 × 旋轉值」，緩衝區永遠照目前的邏輯方向（直式 1440 寬）排列；
  直式時寫入的旋轉值是 1（「啟動旋轉」），旋轉 90 度時寬高互換。
- `disp_eink_update2`（32 位元 ARM 的欄位依序）：`area` 指標（`x_top`、`y_top`、`x_bottom`、`y_bottom`，四個 u32，右下含）、
  `layer_num`（1）、`update_mode`（波形＋旗標）、`lyr_cfg2` 指標、`frame_id` 指標（u32，驅動寫回）、`rotate` 指標（u32）、`cfa_use`（0）。
- 圖層設定 `disp_layer_config2`：`info`、`enable`（true）、`channel`（0）、`layer_id`（1）。`info` 是 `disp_layer_info2`：
  `mode`（0＝buffer）、`zorder`（0）、`alpha_mode`（1）、`alpha_value`（0xFF）、`screen_win`（x、y 為 i32，寬高 u32）、
  `b_trd_out`（false）、`out_trd_mode`（0）、`fb`（見下）、`id`（0）、`atw`（`used` bool、`mode` i32、`b_row` u32、`b_col` u32、`colf_fd` i32，全 0）。
  `fb` 是 `disp_fb_info2`：`fd`（0）、`y8_fd`（ion 的 fd）、`size[3]`（第一個是寬高，其餘 0）、`align[3]`（0）、
  `format`（0x50）、`color_space`（`DISP_GBR_F` = 0x200）、`trd_right_fd`（0）、`pre_multiply`（true）、
  `crop`（x、y、寬、高四個 i64，寬高要左移 32 位元＝定點數）、`flags`（0）、`scan`（0）、`eotf`（`DISP_EOTF_GAMMA22` = 4）、
  `depth`、`fbd_en`、`metadata_fd`、`metadata_size`、`metadata_flag`（全 0）。`fb` 在 C 裡跟一個 u32 顏色共用 union。
  旋轉 90 度時 `screen_win`、`size[0]`、`crop` 的寬高都要互換。
- `update_mode` = 波形 | 旗標。Zen 只用 DU（快速）、GL16（一般）、GC16（全畫面重刷），其餘列出備查：

  | 波形 | 值 | 說明 |
  |---|---|---|
  | INIT | `0x01` | |
  | DU | `0x02` | 只有黑白，快 |
  | GC16 | `0x04` | 全閃、16 階 |
  | A2 | `0x10` | 最快、黑白 |
  | GL16 | `0x20` | 介面用、不閃 |
  | GLR16／GLD16 | `0x40`／`0x80` | |
  | GU16 | `0x84` | |
  | GCK16／GLK16 | `0x90`／`0x94` | 深色模式的 GC16／GL16 |

  | 旗標 | 值 | 何時帶 |
  |---|---|---|
  | 部分更新 | `0x400` | 全畫面重刷以外 |
  | 不合併 | `0x8000_0000` | 全畫面重刷 |
  | 黑白 | `0x0040_0000` | A2 |
  | REGAL | `0x0008_0000` | GLR16、GLD16 |
  | Y1 抖色 | `0x0180_0000` | |

### 手寫模式

- `DISP_EINK_SET_NTX_HANDWRITE_ONOFF`（`0x4015`）：參數跟其他 disp 命令一樣是 7 個 `unsigned long`，第一個是開（1）或關（0）。
  開著時 DU、A2 走驅動給手寫用的快速路徑（不做圖層重疊檢查），延遲較低，其他波形不受影響；
  `DISP_EINK_UPDATE2` 拿不到有意義的 frame id（是 0），沒辦法等更新完成。
- 驅動的影像處理執行緒在手寫模式會一直跑、佔滿一個核心，直到下一次「不是 DU／A2」的更新。
  **一直只送 DU 會讓驅動卡死、被看門狗重開機**；夾著其他種類的更新同樣危險。所以每次抬筆都照「關手寫模式、送灰階（GL16）更新、再打開」（Nickel 也這樣做）。
- 至少兩個核心在線上比較順（Nickel 的筆記本用三個）；第二個核心關著時寫 `/sys/devices/system/cpu/cpu1/online`，
  結束手寫模式時（是 Zen 打開的才）寫 `0` 關回去，閒著時少一個核心耗電。
- 核心：Sage 是 Allwinner B300（4 個 Cortex-A7，1.8 GHz）。Zen 啟動時把 `cpu1` 以後在線上的核心都關掉（寫 `0` 到 `cpuN/online`），
  平常只用一個核心；回到 Nickel 後由 Nickel 自己開關核心（社群說 Nickel 大多時候也只開一個）。
- CPU governor：`/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor`，可用的列在同目錄的 `scaling_available_governors`。
  有 `powersave`（固定最低頻率）時 Zen 啟動就切過去，手寫模式中切回啟動時的 governor；Zen 結束（包含當掉）由 `zen.sh` 還原。
  **還沒在實機確認**：可用的 governor、第二個核心是否跟著第一個、翻頁變慢多少、實際省不省電。
- Zen 的做法（`device::kobo`）：進入手寫模式時打開，結束、休眠、離開時關掉；手寫模式中灰階更新不等完成，免得卡住下一筆。

## 找輸入裝置

- 裝置的編號與 `by-path` 名稱不保證固定，依功能找：讀 `/proc/bus/input/devices`。每個裝置一段、以空行分隔；
  `N: Name=` 是名稱，`H: Handlers=` 裡的 `eventN` 是 `/dev/input/eventN`，`B: KEY=`、`B: ABS=` 是支援的代碼位元圖。
- 位元圖是十六進位、以空白分成核心的 `long`（Sage 是 32 位元核心），最高位的字在前、前導零省略；
  代碼 `c` 在從右數第 `c / 32` 個字的第 `c % 32` 位。
- 觸控面板：`ABS` 有 `ABS_MT_POSITION_X`（0x35）的裝置。按鍵：`KEY` 有 193、194、116、59 或 35 其中之一的其他裝置。
- 讀不到這個檔時才用固定路徑（觸控 `/dev/input/by-path/platform-0-0010-event` 或 `/dev/input/event1`；按鍵見「按鍵」一節）。
- 面板座標的範圍用 `ioctl(EVIOCGABS(代碼))` 讀：請求碼 `0x80184540 | 代碼`，回傳 6 個 i32（值、最小、最大、fuzz、flat、解析度）；
  最大值換成螢幕像素再做下面的座標轉換。讀不到時當成跟螢幕像素一樣。

## 觸控與手寫筆

- 觸控面板是 Elan（裝置怎麼找見上一節）。
- Linux multi-touch protocol B：`ABS_MT_TRACKING_ID`（0x39，-1 表示離開）、`ABS_MT_POSITION_X`（0x35）、`ABS_MT_POSITION_Y`（0x36）、
  `ABS_MT_PRESSURE`（0x3a）、`ABS_MT_TOOL_TYPE`（0x37：0 手指、1 筆），每組以 `EV_SYN`／`SYN_REPORT` 結束。
  面板只在數值改變時送事件，沒送的欄位沿用上一組的值。
- 座標轉換（直式、旋轉值 1）：面板的 X、Y 互換；換完的 X 軸要鏡像（`螢幕 x = 寬 − 1 − 面板的 Y`、`螢幕 y = 面板的 X`）。
  其他方向：旋轉值為奇數時互換 X、Y；X 軸在旋轉值 0、1 時鏡像，Y 軸在旋轉值 0、3 時鏡像。寬高取目前方向的。
- 手寫筆（Kobo Stylus）走同一個裝置、`ABS_MT_TOOL_TYPE` 是 1。筆的接觸偶爾會在一組報告裡消失再出現，
  短時間（約 0.1 秒）內、距離不遠（約 8 公釐，寫得快時 0.1 秒會移動好幾公釐）就重新接上的要當成同一筆畫。筆身按鈕：橡皮擦 `331`（另一顆 `332` 不使用）。
- 筆靠近螢幕還沒碰到時（懸停）面板照樣回報位置。這次接觸回報過壓力、而且壓力是 0 時當成懸停：
  壓下去才「落下」，壓力回到 0 就「抬起」；沒回報過壓力的接觸一律當成碰到。實機的回報方式還沒確認。
- 手掌：寫字時手掌壓在螢幕上會被當成手指。筆最後一次碰到螢幕後 0.6 秒內的觸控丟掉；要完全不理觸控用「手寫模式」。
- `struct input_event` 在 32 位元 ARM 上是 16 位元組：秒（i32）、微秒（i32）、type（u16）、code（u16）、value（i32）。

## 按鍵

- 翻頁鍵在 `/dev/input/by-path/platform-gpio-keys-event`（找不到時 `/dev/input/event0`）：`KEY_BACKWARD` 193、`KEY_FORWARD` 194。
  直式時 193 是上一頁。轉向後用觸控同一套座標轉換算出兩顆鍵在畫面上的位置，左邊或上面那顆是上一頁
  （`events::buttons_flipped`：驅動旋轉值 0、3 對調，也就是倒過來與其中一個橫式；還沒在實機確認）。
- 電源鍵在 `/dev/input/by-path/platform-bd71828-pwrkey.6.auto-event`（或 `.4.auto`、無編號的版本）：`KEY_POWER` 116。
- 皮套磁鐵（睡眠套）：按鍵代碼 59 或 35，按下＝闔上、放開＝打開。Zen 闔上時休眠
  （0.1.15 以前寫反了，打開時才休眠；**這個方向還沒在實機確認**）。
- 重力感應（Zen 未使用）：`EV_MSC`／`MSC_RAW`，值 0x17～0x1a 依序是直式朝下、直式朝上、橫式向右、橫式向左。
- 事件值：0 放開、1 按下、2 重複。
- 觸控裝置的 `read` 失敗時，Zen 隔一下重新找、重新開（間隔加倍到 5 秒）。待機後偶爾觸控與筆沒反應、按鍵正常的情形
  懷疑是讀觸控的執行緒因此結束，**還沒在實機確認**。

## 前光

- 亮度：寫 0～100 的整數到 `/sys/class/backlight/mxc_msp430.0/brightness`。
- 色溫：寫 0～10 的整數到 `/sys/class/leds/aw99703-bl_FL1/color`，0 最冷、10 最暖。

## 電池

- 在 `/sys/class/power_supply/` 底下找 `type` 是 `Battery`、有 `capacity` 的資料夾（名稱依機型不同，不寫死）；
  沒有時用第一個有 `capacity` 的。`capacity` 是 0～100，`status` 是 `Charging`、`Discharging`、`Full`…（Sage 是 `battery`）。
- 電量 15% 以下且沒在充電時，狀態列顯示「電量低」。

## 啟動、退出與休眠

- 從 NickelMenu 啟動：在 `/mnt/onboard/.adds/nm/` 放一個設定檔，一行
  `menu_item:main:Zen:cmd_spawn:quiet:cp -f /mnt/onboard/.adds/zen/zen.sh /tmp/zen.sh && exec /bin/sh /tmp/zen.sh`
  （NickelMenu 把這行交給 `/bin/sh -c`，在 `/` 底下執行；先複製到 `/tmp` 的原因見「連線到電腦」）。
  新版韌體（4.23.15505 起）沒有左上角的主選單，NickelMenu 在底下的分頁列加一個按鈕，點了開選單（只有一項也一樣）。
  按鈕的名字與圖示用 NickelMenu 的實驗性設定換：`experimental:menu_main_15505_label`、`_icon`、`_icon_active`（圖示是 QPixmap 讀得了的路徑，
  NickelMenu 縮放成原本圖示的大小；讀不了時用回原本的）。NickelMenu 本身由 `.kobo/KoboRoot.tgz` 安裝，會解出 `.adds/nm/doc`。
- 啟動腳本要做的事：記下 Nickel 行程的環境變數（`/proc/<pid>/environ` 裡的 `INTERFACE`、`WIFI_MODULE`、`NICKEL_HOME`、`LANG`），
  `sync`，結束 Nickel 與它的輔助行程（`nickel`、`hindenburg`、`sickel`、`fickel`、`adobehost`、`foxitpdf`、`iink`、`dhcpcd-dbus`、`dhcpcd`、`fmon`），
  關掉 Wi-Fi，執行 Zen。Zen 結束後依它留下的標記檔重新開機或連線到電腦，否則重新啟動 Nickel。
- 讀 `/mnt/onboard/.kobo/version`（逗號分隔，第 6 欄是型號）可以確認是 Sage（383）。
- Sage 的 Wi-Fi 模組是 `wlan_drv_gen4m`：關閉時結束 `udhcpc`、`wpa_cli -i <介面> terminate`、`ifconfig <介面> down`，
  再寫 `0` 到 `/dev/wmtWifi`（這個模組不卸載）。
- 重新啟動 Nickel 前把啟動腳本的 stdout／stderr 改到 `/dev/null`：Nickel 會繼承它們，開著 `/mnt/onboard` 上的檔案時
  接 USB 卸不下儲存空間，Mac 寫的檔 Kobo 看到的是舊的快取（2026-12-08 實測，新裝的執行檔一執行就 Segmentation fault）。
- 重新啟動 Nickel：`LD_LIBRARY_PATH=/usr/local/Kobo`，在 `/` 底下背景執行 `/usr/local/Kobo/hindenburg` 與
  `/usr/local/Kobo/nickel -platform kobo -skipFontLoad`，再 `udevadm trigger`。開機動畫是 `/etc/init.d/on-animator.sh`。
- 休眠：關前光、寫 `1` 到 `/sys/power/state-extended`，等 2 秒、`sync`，寫 `mem` 到 `/sys/power/state`（醒來後才返回），
  再寫 `0` 到 `/sys/power/state-extended`、開回前光。
- 寫 `mem` 可能被核心拒絕（剛好有喚醒事件），隔 1 秒再試。Kobo 也會沒有按鍵就醒來：醒來後 1.5 秒內
  沒有按下任何鍵、碰螢幕或打開皮套，就當成不是使用者叫醒的，再睡回去；連續 10 次就留在畫面上。
  叫醒用的電源鍵還按著時等它放開（最多 5 秒），放開不會又讓它睡回去。
  2026-12-10 記錄檔：剛按電源鍵後第一次寫 `mem` 幾乎都被拒絕（`Operation not permitted`），隔 1 秒再試就睡著。
- 定時叫醒：寫「+秒數」到 `/sys/class/rtc/rtc0/wakealarm` 設定 RTC 鬧鐘（已經設了時要先寫 `0` 取消，核心才收新的），
  響了會把機器從休眠叫醒（**還沒在實機確認 Sage 的 RTC 能叫醒**；叫不醒時要等下一次自己醒來才會發現過了時限）。
  Zen 用它做 `power-off-after`：睡到時限沒人叫醒就留下 `.poweroff`、畫「已關機」，`zen.sh` 執行 `poweroff`。
- 淺睡（`standby-after`）：寫 `standby` 到 `/sys/power/state`（讀這個檔沒有 `standby` 就不做），醒來後才返回。
  跟休眠不同，**不寫 `state-extended`**：寫了觸控面板跟著睡、碰螢幕叫不醒。畫面與前光不動，翻頁鍵、觸控叫得醒。
  接著電源時不做（社群回報部分機型會弄壞核心的電源管理）。核心偶爾拒絕是正常情形（社群回報 sunxi 在螢幕剛更新完時會拒絕；
  Libra 2 有沒讀完的輸入時也拒絕，接過 USB 之後一直拒絕到重開機），Zen 隔一下再試。
  以上的行為取自 Kobo 社群的回報。2026-12-25 在 Sage 實機驗收通過（叫得醒、準時休眠；省電幅度沒有記錄數字）。
  社群回報 Sage 的核心偶爾丟掉叫醒的按鍵事件，或翻了頁但螢幕沒更新。
- 量睡了多久要用真實時間（`CLOCK_REALTIME`）：`CLOCK_MONOTONIC`（Rust 的 `Instant`）在休眠時不走。
- 離開：電源鍵按住 3 秒以上再放開（不靠觸控）。整台沒反應時按住電源鍵約 20 秒會強制關機，開機後回到 Nickel。
- 時區：時鐘用 `/etc/localtime`（尚未在實機確認是否等於 Nickel 裡設定的時區）。

## 連線到電腦

Zen 執行時 Nickel 已經停掉，沒有人把儲存空間交給電腦，Zen 自己做。以下的模組、參數與 ID 來自 Kobo 社群公開的 USB 大量儲存說明，
**還沒在實機確認**。

- 線有沒有接著：`/sys/class/power_supply/` 底下 `type` 是 `USB` 的資料夾（Sage 上有 `ac`、`battery`、`usb` 三個），`online` 不是 `0` 時接著電腦
  （2026-12-09 實測：Sage 接 Mac 時 `usb` 與 `ac` 的 `online` 都是 `2`；原本只認 `1`，連線兩三秒就被當成拔線而斷開）。
  Zen 不偵測線（不開看線的執行緒，閒著時不必醒來），只有 `zen.sh` 在連線期間每秒看一次有沒有拔線。
- 使用者從書庫主選單選「連線到電腦」後 Zen 把螢幕換成「已連線到電腦」（電子紙停在這一頁）、留下 `~/.local/state/zen/.usb`、結束，其餘由 `zen.sh` 做：
  1. 開著 `/mnt/onboard` 上任何檔案都卸載不了，所以腳本從 `/tmp` 的複本執行、工作目錄是 `/`，輸出一律丟到 `/dev/null`。
     複製由 NickelMenu 的選單項目做，執行的 shell 從沒開過 `/mnt/onboard` 上的腳本。腳本自己複製再 `exec /bin/sh` 行不通：
     Kobo 的 busybox 執行 `/bin/sh` 不換行程（行程名稱還是 `zen.sh`），讀原本腳本的描述元（10，被 shell 搬到 11）一直開著、關不掉
     （2026-12-09、12-10 記錄檔：`/proc/<pid>/fd/10 → …/zen.sh` 擋住卸載，畫面顯示「正被使用：zen.sh」）。
     舊的選單項目直接執行 `.adds/zen/zen.sh` 時仍會這樣失敗；不改用延遲卸載，因為檔案系統還被參照時，掛回來會沿用舊的快取、看不到電腦寫的內容。
  2. 從 `/proc/mounts` 讀 `/mnt/onboard` 的裝置、檔案系統與掛載選項（不寫死分割區）；從 `.kobo/version` 讀序號（第 1 欄）與韌體版本（第 3 欄）。
  3. `sync`、寫 `3` 到 `/proc/sys/vm/drop_caches`、`umount /mnt/onboard`。失敗時看有沒有行程開著上面的檔案（`fd`、`cwd`，以及 `maps` 裡可寫的共享對應 `rw-s`）；只讀或私有的 mmap（執行檔、函式庫）不會寫回，不算：
     沒有就改用 `umount -l`（延遲卸載）；有就列出那些行程、隔 1 秒再試，最多 10 次，還是不行才不連線，
     重新開 Zen 顯示原因與那些行程的名稱（不讓它跟電腦同時寫同一個檔案系統）。
     只試一次時「Kobo 的儲存空間正被使用」是機率性的：剛接上線時可能有短暫的行程（例如 udev 的規則）開著上面的檔案。
  4. 核心模組在 `/drivers/<平台>/`（平台是 Nickel 的 `PLATFORM` 環境變數；沒有時找 `/drivers/*`）：
     有 `g_mass_storage.ko` 就用它，參數 `file=<裝置> stall=0 removable=1 idVendor=0x2237 idProduct=0x4231 iManufacturer=Kobo iProduct=eReader-<韌體版本> iSerialNumber=<序號>`；
     否則用 `usb/gadget/g_file_storage.ko`（同一層有 `arcotg_udc.ko` 時先載入、等 2 秒），參數名稱不同：ID 是 `vendor`、`product`，字串是 `vendor_id`、`product_id`、`SN`。
     0x2237 是 Kobo 的 USB 廠商 ID，0x4231 是 Sage 的產品 ID。
  5. 等到拔線（`online` 連續 3 秒是 `0`：充電狀態切換時可能短暫變 `0`）或電腦退出（gadget 的 `lun*/file` 變成空的）；`rmmod` 模組。
     連線、斷線與短暫離線都記下時間與各電源的 `type`／`online`／`status`。
  6. `dosfsck -a -w <裝置>`（失敗再跑一次），用原本的選項掛回 `/mnt/onboard`；掛不回來就重新開機。再開 Zen。
