#!/bin/bash
# 配布用の圧縮ファイルを作る。WSLで実行
set -euo pipefail
W=$(cd "$(dirname "$0")" && pwd)
D=$W/dist
L=${XDG_CACHE_HOME:-$HOME/.cache}/raspalert-build/src/target
V=$(sed -n 's/^version = "\(.*\)"\r\{0,1\}$/\1/p' "$W/Cargo.toml" | head -1)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/out"
pack() {  # 名前 実行ファイル 圧縮後のファイル名 形式
  local n=raspalert-$V-$1
  local d=$tmp/$n
  mkdir -p "$d/licenses"
  install -m 755 "$2" "$d/$3"
  install -m 644 "$W/LICENSE" "$d/LICENSE.txt"
  # リポジトリ内へのリンクを、配布物の中の場所に直す
  sed -e 's|\[Releases\](../../releases)|Releases|' -e 's|(LICENSE)|(LICENSE.txt)|' -e 's|\[notices\](notices)|[licenses](licenses)|' "$W/README.md" > "$d/README.md"
  cp -r "$W/notices/." "$d/licenses/"
  cp "$W/assets/OFL-NotoSansCJK.txt" "$d/licenses/"
  find "$d" -type d -exec chmod 755 {} +
  find "$d/licenses" "$d/README.md" -type f -exec chmod 644 {} +
  if [ "$4" = zip ]; then (cd "$tmp" && zip -qrX "out/$n.zip" "$n")
  else tar -C "$tmp" --owner=0 --group=0 --numeric-owner -czf "$tmp/out/$n.tar.gz" "$n"; fi
}
pack windows-x64 "$W/target/x86_64-pc-windows-msvc/release/raspalert.exe" raspalert.exe zip
pack windows-x86 "$W/target/i686-pc-windows-msvc/release/raspalert.exe" raspalert.exe zip
pack windows-arm64 "$W/target/aarch64-pc-windows-msvc/release/raspalert.exe" raspalert.exe zip
pack linux-x64 "$L/x86_64-unknown-linux-gnu/release/raspalert" raspalert tar
pack linux-arm64 "$L/aarch64-unknown-linux-gnu/release/raspalert" raspalert tar
(cd "$tmp/out" && sha256sum raspalert-* > SHA256SUMS.txt)
mkdir -p "$D"
rm -f "$D"/raspalert-* "$D/SHA256SUMS.txt"
cp "$tmp"/out/* "$D/"
ls -la "$D"
