# 启动拾页阅读
# 用法：powershell -ExecutionPolicy Bypass -File scripts\run.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$exe = Join-Path $root 'ReaderApp\bin\x64\Debug\net8.0-windows10.0.19041.0\ReaderApp.exe'
if (-not (Test-Path $exe)) {
    throw "未找到 $exe，请先运行 scripts\build.ps1"
}
Start-Process -FilePath $exe
Write-Host "已启动：$exe"
