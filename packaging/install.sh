#!/bin/sh
# 把 target/zen-dist 複製到接上 USB 的 Kobo，然後退出（--no-eject 不退出）。
# 只新增或覆蓋 Zen 自己的檔案，不刪裝置上的任何東西；設定、閱讀進度與筆跡在 XDG 資料夾裡（見 docs/formats.md）、不在 dist 裡，所以不會被蓋掉。
set -eu
cd "$(dirname "$0")/.."

kobo=/Volumes/KOBOeReader
eject=yes
for argument in "$@"; do
    case "$argument" in
        --no-eject) eject=no ;;
        *) echo "install：不認得的參數 $argument" >&2; exit 2 ;;
    esac
done

if [ ! -d "$kobo/.kobo" ]; then
    echo "install：找不到 Kobo（$kobo），請用 USB 接上並在 Kobo 上按「連線」" >&2
    exit 1
fi
model=$(cut -d, -f6 "$kobo/.kobo/version" 2>/dev/null || true)
if [ "$model" != "00000000-0000-0000-0000-000000000383" ] && [ "${model##*-}" != "383" ]; then
    echo "install：這台的型號是「$model」，Zen 只支援 Kobo Sage（383）" >&2
    exit 1
fi
if [ ! -d "$kobo/.adds/nm" ]; then
    echo "install：沒有 .adds/nm，請先安裝 NickelMenu（Zen 從它的選單啟動）" >&2
    exit 1
fi

# ditto 只合併不刪除；不帶資源分支與延伸屬性，FAT 上才不會多出 ._ 檔
ditto --norsrc --noextattr --noqtn target/zen-dist/zen "$kobo/.adds/zen"
ditto --norsrc --noextattr --noqtn target/zen-dist/nm/zen "$kobo/.adds/nm/zen"
sync
echo "install：已安裝到 $kobo/.adds/zen"

if [ "$eject" = yes ]; then
    diskutil eject "$kobo"
fi
