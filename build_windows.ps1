# Windows版（x64・x86・ARM64）のビルド。実行ファイルにローカルのパスを残さない
$sep = [char]0x1f
$env:CARGO_ENCODED_RUSTFLAGS = @('-C', 'target-feature=+crt-static',
  "--remap-path-prefix=$HOME=home", "--remap-path-prefix=$PSScriptRoot=raspalert") -join $sep
Set-Location $PSScriptRoot
foreach ($t in 'x86_64-pc-windows-msvc', 'i686-pc-windows-msvc', 'aarch64-pc-windows-msvc') {
  "== $t"; cargo build --release --target $t 2>&1 | Select-Object -Last 1 | ForEach-Object { "$_" }
  if ($LASTEXITCODE) { exit $LASTEXITCODE }
}
