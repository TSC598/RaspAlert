#!/bin/bash
# Linux版（x64・ARM64）のビルド。WSLのUbuntuで実行。glibc 2.17以降に対応
# 必要なもの：Rust、cargo-zigbuild、zig、rsync
set -euo pipefail
src=$(cd "$(dirname "$0")" && pwd)
work=${XDG_CACHE_HOME:-$HOME/.cache}/raspalert-build
zig=$(command -v zig0.15 || command -v zig)
mkdir -p "$work/bin" "$work/src"
rsync -a --delete --exclude /target --exclude /target2 --exclude /dist --exclude /sound_candidates "$src/" "$work/src/"
export PATH=$work/bin:$HOME/.cargo/bin:/usr/bin:/bin
ln -sf "$zig" "$work/bin/zig"
zig version
cd "$work/src"
# 実行ファイルにローカルのパスを残さない
export RUSTFLAGS="--remap-path-prefix=$HOME=home --remap-path-prefix=$PWD=raspalert"
for t in x86_64 aarch64; do
  echo "== $t"
  out=target/$t-unknown-linux-gnu/release/raspalert
  rm -f "$out"
  cargo zigbuild --release --locked --target $t-unknown-linux-gnu.2.17
  ls -la "$out"
done
