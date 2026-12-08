#!/bin/sh
# 在 Kobo 上啟動 Zen：停掉 Nickel 與 Wi-Fi，執行 Zen，結束後重新開機或把 Nickel 開回來。
# 由 NickelMenu 呼叫；輸出寫到同一個資料夾的 zen.log（上一次的改名成 zen.log.old）。步驟見 docs/hardware.md「啟動、退出與休眠」。

home=/mnt/onboard/.adds/zen
cd "$home" || exit 1
[ -e "$home/zen.log" ] && mv -f "$home/zen.log" "$home/zen.log.old"
exec >"$home/zen.log" 2>&1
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

rm -f "$home/.reboot"
"$home/zen"
echo "zen.sh：zen 結束，代碼 $?"
sync

if [ -e "$home/.reboot" ]; then
    rm -f "$home/.reboot"
    reboot
    exit 0
fi

# 把 Nickel 開回來
export LD_LIBRARY_PATH=/usr/local/Kobo
cd / || exit 1
/usr/local/Kobo/hindenburg &
/usr/local/Kobo/nickel -platform kobo -skipFontLoad &
udevadm trigger &
