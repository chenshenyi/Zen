#!/bin/sh
# 重新產生 docs/screenshots/：合成的書庫與書目（zen-sim --samples）、固定的時間與電量，照 packaging/screenshots/ 的腳本截圖。
set -eu
cd "$(dirname "$0")/.."

work=build/screenshots
rm -rf "$work"
mkdir -p "$work" docs/screenshots
cargo build --release --quiet --locked --bin zen-sim
sim=target/release/zen-sim
"$sim" --samples "$work/sample"
for script in packaging/screenshots/*.txt; do
    name=$(basename "$script" .txt)
    cp -R "$work/sample" "$work/root-$name"
    "$sim" --root "$work/root-$name" --out docs/screenshots "$script"
done
