#!/bin/bash
# 開発版のビルド。Git Bashで実行
cd "$(dirname "$0")/.."
cargo build --release --target x86_64-pc-windows-msvc --target-dir target2/dev --config profile.release.debug-assertions=true --config 'profile.release.lto=false' --config profile.release.codegen-units=16 2>&1 | grep -E "^(error|warning)|Finished" -A9 | head -${1:-70}
