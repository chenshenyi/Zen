#!/bin/sh
# 在 Kobo 上啟動 Zen：停掉 Nickel 與 Wi-Fi，執行 Zen，結束後重新開機、關機或把 Nickel 開回來。
# 由 NickelMenu 呼叫。程式在 .adds/zen/；設定與書庫照 XDG 放在 HOME（/mnt/onboard）底下，
# 輸出寫到 ~/.local/state/zen/zen.log（上一次的改名成 zen.log.old）。步驟見 docs/hardware.md「啟動、退出與休眠」。
# Zen 要連線到電腦時（留下 .usb），這裡把儲存空間交給電腦，拔線或電腦退出後掛回來、再開 Zen（「連線到電腦」）。

# 連線到電腦時要卸載 /mnt/onboard，這個腳本不能開著上面的檔，所以從 /tmp 的複本執行。
# NickelMenu 的選單項目（packaging/kobo/nm/zen）先複製再用 /bin/sh 執行 /tmp 那份，shell 從頭到尾沒開過這裡的檔。
# 直接執行這裡的檔時（舊的選單項目）才在這裡複製、exec；但 Kobo 的 busybox 執行 /bin/sh 不換行程，
# 讀這個檔的描述元（10，之後被 shell 搬到 11）一直開著、關不掉，連線到電腦會失敗、顯示「正被使用：zen.sh」
# （2026-12-10 記錄檔：/proc/<pid>/fd/10 → …/zen.sh，行程名稱還是 zen.sh）。
# 不改用延遲卸載：檔案系統還被參照時，掛回來會沿用舊的快取，看不到電腦寫的內容
case "$0" in
    /tmp/zen.sh) ;;
    *)
        cp -f "$0" /tmp/zen.sh || exit 1
        exec /bin/sh /tmp/zen.sh "$@"
        ;;
esac

# 關掉這個行程開著、指向 /mnt/onboard 的檔案描述元（shell 自己讀腳本用的關不掉，見上面）
close_onboard_fds() {
    for link in /proc/$$/fd/*; do
        fd=${link##*/}
        [ "$fd" -gt 2 ] 2>/dev/null || continue
        case "$(readlink "$link" 2>/dev/null)" in
            /mnt/onboard*) eval "exec $fd<&-" ;;
        esac
    done
}
close_onboard_fds

home=/mnt/onboard/.adds/zen
# Zen 的 HOME；只給 zen 這個程序，Nickel 重新啟動時沿用原本的環境
zen_home=/mnt/onboard
state="$zen_home/.local/state/zen"
log="$state/zen.log"
# 工作目錄不留在 /mnt/onboard（連線到電腦時要卸載）
cd / || exit 1
mkdir -p "$state"
[ -e "$log" ] && mv -f "$log" "$state/zen.log.old"
exec >"$log" 2>&1
echo "zen.sh：$(date)"

# 只在 Sage（383）上執行
model=$(cut -d, -f6 /mnt/onboard/.kobo/version)
case "$model" in
    *383) ;;
    *) echo "zen.sh：型號 $model 不是 Kobo Sage"; exit 1 ;;
esac

# 記下 Nickel 的環境變數：Wi-Fi 介面與模組、Nickel 的家目錄、語言
nickel_pid=$(pidof nickel | cut -d' ' -f1)
if [ -n "$nickel_pid" ]; then
    for name in INTERFACE WIFI_MODULE NICKEL_HOME LANG PLATFORM; do
        value=$(tr '\0' '\n' <"/proc/$nickel_pid/environ" | sed -n "s/^$name=//p")
        [ -n "$value" ] && export "$name=$value"
    done
fi
INTERFACE=${INTERFACE:-wlan0}

sync
killall -q -TERM nickel hindenburg sickel fickel adobehost foxitpdf iink dhcpcd-dbus dhcpcd fmon
sleep 1

# 關掉 Wi-Fi（Sage 的模組 wlan_drv_gen4m 不卸載，寫 0 到 /dev/wmtWifi）
killall -q -TERM udhcpc
wpa_cli -i "$INTERFACE" terminate
ifconfig "$INTERFACE" down
[ -e /dev/wmtWifi ] && echo 0 >/dev/wmtWifi

# 停掉 Nickel 之後還在跑的程式（不含核心執行緒：它們的 cmdline 是空的）與 CPU 的狀態，給省電的檢查用
remaining=$(for process in /proc/[0-9]*; do
    tr -d '\0' <"$process/cmdline" 2>/dev/null | grep -q . && cat "$process/comm" 2>/dev/null
done | sort | uniq -c | awk '{ printf "%s%s×%s", (NR > 1 ? "、" : ""), $2, $1 }')
echo "zen.sh：還在跑的程式：$remaining"
echo "zen.sh：CPU：線上 $(cat /sys/devices/system/cpu/online 2>/dev/null)，調速 $(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor 2>/dev/null)，$(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq 2>/dev/null) kHz"

# 連線到電腦期間的輸出先寫在這裡，掛回 /mnt/onboard 後接到記錄檔後面
usb_log=/tmp/zen-usb.log

# USB 線有沒有接著：type 是 USB 的電源的 online 不是 0（Sage 接 Mac 時是 2，不是 1）；沒有這個電源時看電池是不是在放電
usb_online() {
    for supply in /sys/class/power_supply/*; do
        if [ "$(cat "$supply/type" 2>/dev/null)" = USB ] && [ -e "$supply/online" ]; then
            value=$(cat "$supply/online" 2>/dev/null)
            [ -n "$value" ] && [ "$value" != 0 ]
            return
        fi
    done
    [ "$(cat /sys/class/power_supply/*/status 2>/dev/null | head -n 1)" != Discharging ]
}

# 連續幾秒沒有 USB 電源才算拔線
UNPLUGGED_CHECKS=3

# 各電源的 type、online、status（記錄斷線的原因）
supplies() {
    for supply in /sys/class/power_supply/*; do
        printf '%s %s online=%s status=%s　' "${supply##*/}" "$(cat "$supply/type" 2>/dev/null)" \
            "$(cat "$supply/online" 2>/dev/null)" "$(cat "$supply/status" 2>/dev/null)"
    done
}

# /proc/<pid>/… 的行程名稱
comm_of() {
    pid=${1#/proc/}
    cat "/proc/${pid%%/*}/comm" 2>/dev/null
}

# 開著 /mnt/onboard 上的檔案、工作目錄在那裡，或以可寫的共享方式 mmap 了上面檔案的行程：有這些就不連線，
# 免得它跟電腦同時寫同一個檔案系統。maps 只讀或私有的對應（執行檔、函式庫）不會寫回，延遲卸載後不影響電腦，
# 只由 mapped 記下來
holders() {
    for link in /proc/[0-9]*/fd/* /proc/[0-9]*/cwd; do
        target=$(readlink "$link" 2>/dev/null)
        case "$target" in
            /mnt/onboard*) echo "  $link → $target（$(comm_of "$link")）" ;;
        esac
    done
    for maps in /proc/[0-9]*/maps; do
        mapped=$(awk '$2 ~ /^.w.s/ && $6 ~ /^\/mnt\/onboard/ { print $2, $6; exit }' "$maps" 2>/dev/null)
        if [ -n "$mapped" ]; then echo "  $maps → $mapped（$(comm_of "$maps")）"; fi
    done
}

# 只讀或私有地 mmap 了 /mnt/onboard 上檔案的行程（不擋連線，記錄用）
mapped() {
    for maps in /proc/[0-9]*/maps; do
        mapped=$(awk '$2 !~ /^.w.s/ && $6 ~ /^\/mnt\/onboard/ { print $2, $6; exit }' "$maps" 2>/dev/null)
        if [ -n "$mapped" ]; then echo "  $maps → $mapped（$(comm_of "$maps")）"; fi
    done
}

# 卸載失敗時最多試幾次（每次隔 1 秒）
UNMOUNT_TRIES=10

# 卸載 /mnt/onboard。剛接上線時 udev 的規則等短暫的行程可能還開著上面的檔案，失敗就隔 1 秒再試；
# 沒有行程開著檔案（只剩核心或已結束行程的參照）才改用延遲卸載（umount -l）。
# 一直有行程開著檔案時回傳失敗、busy 是那些行程的名稱：不讓它跟電腦同時寫同一個檔案系統
unmount_onboard() {
    try=1
    while :; do
        umount /mnt/onboard && return 0
        open_files=$(holders)
        if [ -z "$open_files" ] && umount -l /mnt/onboard; then
            echo "zen.sh：一般卸載失敗、沒有行程開著檔案，改用延遲卸載（第 $try 次）；只讀 mmap 的行程："
            mapped
            return 0
        fi
        echo "zen.sh：卸不下 /mnt/onboard（第 $try 次，$(date '+%H:%M:%S')）；開著上面檔案的行程："
        echo "$open_files"
        if [ "$try" -ge "$UNMOUNT_TRIES" ]; then
            busy=$(echo "$open_files" | sed -n 's/.*（\(.*\)）$/\1/p' | sort -u | xargs)
            return 1
        fi
        try=$((try + 1))
        sync
        sleep 1
    done
}

# 輸出接回 /mnt/onboard 上的記錄檔
back_to_log() {
    exec >>"$log" 2>&1
    [ -e "$usb_log" ] && cat "$usb_log" && rm -f "$usb_log"
}

# 把儲存空間交給電腦，拔線或電腦退出後掛回來。失敗時 notice 是給 Zen 顯示的原因（標題、換行、說明）
share_usb() {
    notice=""
    serial=$(cut -d, -f1 /mnt/onboard/.kobo/version)
    firmware=$(cut -d, -f3 /mnt/onboard/.kobo/version)
    # shellcheck disable=SC2046
    set -- $(awk '$2 == "/mnt/onboard" { print $1, $3, $4 }' /proc/mounts)
    device=$1 fstype=$2 options=$3
    if [ ! -b "$device" ]; then
        echo "zen.sh：找不到 /mnt/onboard 的裝置（$device）"
        notice=$(printf '無法連線到電腦\n找不到儲存空間')
        return 1
    fi
    # USB 儲存的核心模組：新的是 g_mass_storage，舊的是 g_file_storage（可能要先載入 arcotg_udc）
    module=""
    for folder in ${PLATFORM:+"/drivers/$PLATFORM"} /drivers/*; do
        for candidate in "$folder/g_mass_storage.ko" "$folder/usb/gadget/g_file_storage.ko"; do
            [ -e "$candidate" ] && module=$candidate && break 2
        done
    done
    if [ -z "$module" ]; then
        echo "zen.sh：找不到 USB 儲存的核心模組；/drivers 裡有：$(ls /drivers 2>&1)"
        notice=$(printf '無法連線到電腦\n找不到 USB 儲存的核心模組')
        return 1
    fi
    echo "zen.sh：連線到電腦：$device（$fstype，$options），模組 $module"

    exec >>"$usb_log" 2>&1
    close_onboard_fds
    sync
    echo 3 >/proc/sys/vm/drop_caches
    if ! unmount_onboard; then
        back_to_log
        notice=$(printf '無法連線到電腦\nKobo 的儲存空間正被使用：%s' "${busy:-（不明）}")
        return 1
    fi
    udc=""
    case "$module" in
        */g_mass_storage.ko)
            insmod "$module" file="$device" stall=0 removable=1 idVendor=0x2237 idProduct=0x4231 \
                iManufacturer=Kobo iProduct="eReader-$firmware" iSerialNumber="$serial"
            ;;
        *)
            udc="${module%/*}/arcotg_udc.ko"
            if [ -e "$udc" ]; then insmod "$udc" && sleep 2; else udc=""; fi
            insmod "$module" file="$device" stall=0 removable=1 vendor=0x2237 product=0x4231 \
                vendor_id=Kobo product_id="eReader-$firmware" SN="$serial"
            ;;
    esac
    loaded=$?
    name=${module##*/}
    name=${name%.ko}
    if [ "$loaded" = 0 ]; then
        # 等電腦退出（LUN 的 file 變空）或拔線
        sleep 3
        lun=$(find /sys/devices -path '*/lun*/file' 2>/dev/null | head -n 1)
        echo "zen.sh：已連線（$(date '+%H:%M:%S')）；LUN $lun；$(supplies)"
        # 電源的 online 偶爾會短暫變 0（充電狀態切換時），連續 UNPLUGGED_CHECKS 次才算拔線
        offline=0
        while :; do
            if usb_online; then
                [ "$offline" -gt 0 ] && echo "zen.sh：USB 電源短暫離線 $offline 秒（$(date '+%H:%M:%S')），繼續連線"
                offline=0
            else
                offline=$((offline + 1))
                if [ "$offline" -ge "$UNPLUGGED_CHECKS" ]; then
                    echo "zen.sh：拔線（$(date '+%H:%M:%S')）；$(supplies)"
                    break
                fi
            fi
            if [ -n "$lun" ] && [ -z "$(cat "$lun" 2>/dev/null)" ]; then
                echo "zen.sh：電腦退出了（$(date '+%H:%M:%S')）；$(supplies)"
                break
            fi
            sleep 1
        done
        rmmod "$name"
    else
        echo "zen.sh：載入 $module 失敗（$loaded）"
        notice=$(printf '無法連線到電腦\n載入 USB 儲存的核心模組失敗')
    fi
    [ -n "$udc" ] && rmmod arcotg_udc
    sleep 1

    # 掛回來：先修檔案系統（電腦可能沒退出就拔線），再用原本的選項掛載；掛不回來就重新開機（開機時會檢查）
    if command -v dosfsck >/dev/null; then
        dosfsck -a -w "$device" || dosfsck -a -w "$device"
    fi
    if ! mount -t "$fstype" -o "$options" "$device" /mnt/onboard; then
        echo "zen.sh：掛不回 /mnt/onboard，重新開機"
        sync
        reboot
        exit 1
    fi
    back_to_log
    echo "zen.sh：已掛回 /mnt/onboard"
    [ "$loaded" = 0 ]
}

notice=""
while :; do
    rm -f "$state/.reboot" "$state/.poweroff" "$state/.usb"
    HOME="$zen_home" ZEN_NOTICE="$notice" "$home/zen"
    echo "zen.sh：zen 結束，代碼 $?"
    sync
    [ -e "$state/.usb" ] || break
    rm -f "$state/.usb"
    sync
    share_usb
done

if [ -e "$state/.reboot" ]; then
    rm -f "$state/.reboot"
    reboot
    exit 0
fi

# 休眠太久沒人叫醒（power-off-after）：關機，螢幕停在 Zen 畫好的「已關機」
if [ -e "$state/.poweroff" ]; then
    rm -f "$state/.poweroff"
    echo "zen.sh：關機（$(date)）"
    sync
    poweroff
    exit 0
fi

# 把 Nickel 開回來。先把輸出改到 /dev/null：Nickel 與 hindenburg 會繼承這個 shell 的 stdout／stderr，
# 繼續開著 /mnt/onboard 上的記錄檔的話，之後接 USB 時 Kobo 卸不下儲存空間，Mac 寫進去的檔 Kobo 這邊
# 還是看到舊的快取（2026-12-08 實測：新裝的 zen 執行檔新舊內容混在一起，一執行就 Segmentation fault）
exec >/dev/null 2>&1
export LD_LIBRARY_PATH=/usr/local/Kobo
cd / || exit 1
/usr/local/Kobo/hindenburg &
/usr/local/Kobo/nickel -platform kobo -skipFontLoad &
udevadm trigger &
