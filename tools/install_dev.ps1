# 開発版のインストール。先にbuild_dev.shでビルドする
$ErrorActionPreference = 'Stop'
$src = Join-Path $PSScriptRoot '..\target2\dev\x86_64-pc-windows-msvc\release\raspalert.exe'
$dir = Join-Path $env:LOCALAPPDATA 'Programs\RaspAlert-Dev'
$exe = Join-Path $dir 'raspalert.exe'
Get-Process raspalert -ErrorAction SilentlyContinue | Where-Object Path -eq $exe | Stop-Process -Force -PassThru | Wait-Process
New-Item -ItemType Directory -Force $dir | Out-Null
# 終了直後はファイルが使用中のことがあるため再試行する
for ($i = 1; ; $i++) {
  try { Copy-Item $src $exe -Force -ErrorAction Stop; break }
  catch { if ($i -ge 20) { throw }; Start-Sleep -Milliseconds 500 }
}
$menu = [Environment]::GetFolderPath('Programs')
$sh = New-Object -ComObject WScript.Shell
foreach ($x in @(@('RaspAlert 開発版', ''), @('RaspAlert 開発版（検知テスト）', '--test-detect'))) {
  $l = $sh.CreateShortcut((Join-Path $menu ($x[0] + '.lnk')))
  $l.TargetPath = $exe; $l.Arguments = $x[1]; $l.WorkingDirectory = $dir; $l.Save()
}
Get-FileHash $exe, $src | Format-Table Hash
Get-ChildItem $dir, (Join-Path $menu 'RaspAlert*') | Format-Table Name, Length
