#!/bin/sh
# 在 Kobo 上啟動 Zen：停掉 Nickel 與 Wi-Fi，執行 Zen，結束後重新開機或把 Nickel 開回來。
# 由 NickelMenu 呼叫。程式在 .adds/zen/；設定與書庫照 XDG 放在 HOME（/mnt/onboard）底下，
# 輸出寫到 ~/.local/state/zen/zen.log（上一次的改名成 zen.log.old）。步驟見 docs/hardware.md「啟動、退出與休眠」。

home=/mnt/onboard/.adds/zen
# Zen 的 HOME；只給 zen 這個程序，Nickel 重新啟動時沿用原本的環境
zen_home=/mnt/onboard
state="$zen_home/.local/state/zen"
cd "$home" || exit 1
mkdir -p "$state"
[ -e "$state/zen.log" ] && mv -f "$state/zen.log" "$state/zen.log.old"
exec >"$state/zen.log" 2>&1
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
    for name in INTERFACE WIFI_MODULE NICKEL_HOME LANG; do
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

rm -f "$state/.reboot"
HOME="$zen_home" "$home/zen"
echo "zen.sh：zen 結束，代碼 $?"
sync

if [ -e "$state/.reboot" ]; then
    rm -f "$state/.reboot"
    reboot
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
