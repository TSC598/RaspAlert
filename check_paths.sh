#!/bin/bash
# 配布物にユーザー名が残っていないかを確認する
cd "$(dirname "$0")/dist" || exit 1
me=$(whoami); t=$(mktemp -d); bad=0
for f in *.zip *.tar.gz; do
  d=$t/$f; mkdir "$d"
  case $f in
    *.zip) unzip -q "$f" -d "$d"; own=$(zipinfo -v "$f" | grep -aic "$me") ;;
    *) tar xzf "$f" -C "$d"; own=$(tar tvzf "$f" | grep -aic "$me") ;;
  esac
  body=$(grep -raoi "$me" "$d" | wc -l)
  echo "$f 一覧=$own 中身=$body"
  [ "$own$body" = 00 ] || bad=1
done
rm -rf "$t"
exit $bad
