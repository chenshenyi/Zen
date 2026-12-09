#!/bin/sh
# 發佈到 GitHub：重新編譯、把 target/zen-dist 壓成 zen-dist.tar.gz，建立 v<Cargo.toml 的版本> 的 release。
# 檔名固定：Zen Management 的「安裝 Zen」從 releases/latest/download/zen-dist.tar.gz 下載最新版，
# 並用同一個 release 的 zen-dist.tar.gz.sha256 比對，不符就不裝。
# 要先 commit、push 到 origin/master；同一個版本只發佈一次（再發佈先升 Cargo.toml 的 version）。
set -eu
cd "$(dirname "$0")/.."

if [ -n "$(git status --porcelain)" ]; then
    echo "release：有還沒 commit 的改動" >&2
    exit 1
fi
git fetch --quiet origin master
if [ "$(git rev-parse HEAD)" != "$(git rev-parse origin/master)" ]; then
    echo "release：HEAD 跟 origin/master 不同，先 push 到 master" >&2
    exit 1
fi
pkgid="$(cargo pkgid --quiet)"
version="${pkgid##*[#@]}"
tag="v$version"
if gh release view "$tag" >/dev/null 2>&1; then
    echo "release：$tag 已經發佈過；先升 Cargo.toml 的 version" >&2
    exit 1
fi

packaging/build.sh
archive=target/zen-dist.tar.gz
# 不帶 macOS 的延伸屬性（._ 檔），裝到 Kobo 上的就只有發佈檔本身
COPYFILE_DISABLE=1 tar -czf "$archive" -C target/zen-dist zen nm
# 「雜湊  檔名」（shasum 的格式），檔名不帶路徑
(cd target && shasum -a 256 zen-dist.tar.gz > zen-dist.tar.gz.sha256)
gh release create "$tag" "$archive" "$archive.sha256" --target "$(git rev-parse HEAD)" --title "Zen ${version}" \
    --notes "Kobo Sage 用的 Zen ${version}（$(cat target/zen-dist/zen/VERSION)）。用 Zen Management 的「安裝 Zen」安裝：它會下載這個 release 的 zen-dist.tar.gz。"
echo "release：已發佈 $tag"
