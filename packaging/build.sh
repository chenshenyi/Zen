#!/bin/sh
# 編譯 Kobo 版並組好 target/zen-dist：
#   target/zen-dist/zen/   → 裝置上的 /mnt/onboard/.adds/zen/（執行檔、啟動腳本、字型、NickelMenu 按鈕的圖示、授權與 VERSION）
#   target/zen-dist/nm/zen → 裝置上的 /mnt/onboard/.adds/nm/zen（NickelMenu 的選單項目）
set -eu
cd "$(dirname "$0")/.."

# panic 訊息裡的原始碼路徑換成 ~ 與 .，執行檔才不帶這台電腦的路徑與使用者名稱。
# RUSTFLAGS 會取代 .cargo/config.toml 的 rustflags，所以 target-cpu 要再寫一次（重新編譯跟 lint 的快取分開）
RUSTFLAGS="-C target-cpu=cortex-a8 --remap-path-prefix=$HOME=~ --remap-path-prefix=$PWD=." \
    cargo build --release --locked --target "$ZEN_TARGET" --bin zen

dist=target/zen-dist
rm -rf "$dist"
mkdir -p "$dist/zen/fonts" "$dist/zen/icons" "$dist/nm"
cp "target/$ZEN_TARGET/release/zen" "$dist/zen/zen"
cp packaging/kobo/zen.sh "$dist/zen/zen.sh"
chmod 755 "$dist/zen/zen" "$dist/zen/zen.sh"
cp assets/fonts/Iansui-Regular.ttf assets/fonts/Iansui-OFL.txt "$dist/zen/fonts/"
cp LICENSE "$dist/zen/LICENSE"
# 設定的型別、範圍、預設與設定頁的排法（Zen Management 照這兩份改設定，見 docs/formats.md）
cp packaging/kobo/settings-schema.toml packaging/kobo/settings-layout.toml "$dist/zen/"
# 「版本 commit」，Zen Management 安裝時拿來比較 Kobo 上的版本（不在 git 裡建置時沒有 commit）
pkgid="$(cargo pkgid --quiet)"
commit="$(git rev-parse --short HEAD 2>/dev/null || true)"
printf '%s %s\n' "${pkgid##*[#@]}" "$commit" >"$dist/zen/VERSION"
cp packaging/kobo/nm/zen "$dist/nm/zen"
# NickelMenu 按鈕的圖示：SVG 進 git，PNG 在這裡畫（畫大一點，NickelMenu 會縮成原本圖示的大小）
for icon in icon icon-active; do
    resvg --width 192 --height 192 "packaging/kobo/nm/$icon.svg" "$dist/zen/icons/nickelmenu${icon#icon}.png"
done

# 執行檔裡不能留這台電腦的路徑或使用者名稱
if strings "$dist/zen/zen" | grep -q -e "$HOME" -e "$(id -un)"; then
    echo "build：執行檔裡有本機路徑或使用者名稱" >&2
    exit 1
fi
echo "build：$(du -sh "$dist/zen" | cut -f1) → $dist"
