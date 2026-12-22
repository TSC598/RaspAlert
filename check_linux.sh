#!/bin/bash
# Linux版が必要とするライブラリとglibcの版を表示する
set -e
cd "${XDG_CACHE_HOME:-$HOME/.cache}/raspalert-build/src"
for t in x86_64 aarch64; do
  f=target/$t-unknown-linux-gnu/release/raspalert
  echo "== $t"
  readelf -d $f | grep NEEDED
  echo -n "必要なGLIBC: "; objdump -T $f 2>/dev/null | grep -o 'GLIBC_[0-9.]*' | sort -V | tail -1
done
