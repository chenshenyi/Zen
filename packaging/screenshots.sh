#!/bin/sh
# 重新產生 docs/screenshots/：合成的書庫（zen-sim --samples）、固定的時間與電量，照 packaging/screenshots/ 的腳本截圖。
set -eu
cd "$(dirname "$0")/.."

work=build/screenshots
rm -rf "$work"
mkdir -p "$work" docs/screenshots
cargo build --release --quiet --locked --bin zen-sim
sim=target/release/zen-sim
"$sim" --samples "$work/library"
for script in packaging/screenshots/*.txt; do
    name=$(basename "$script" .txt)
    "$sim" --library "$work/library" --data "$work/data-$name" --out docs/screenshots "$script"
done
