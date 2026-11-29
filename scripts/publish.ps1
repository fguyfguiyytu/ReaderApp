# 发布可移植版本：自包含 .NET 运行时 + Windows App SDK，输出到 dist\ReaderApp-win-x64
# 用法：powershell -ExecutionPolicy Bypass -File scripts\publish.ps1

$ErrorActionPreference = 'Continue'
$root = Split-Path $PSScriptRoot -Parent
$out = Join-Path $root 'dist\ReaderApp-win-x64'
$zip = Join-Path $root 'dist\ReaderApp-win-x64.zip'

$running = Get-Process ReaderApp -ErrorAction SilentlyContinue
if ($running) {
    Write-Host '检测到正在运行的拾页阅读，正在结束进程...'
    $running | Stop-Process -Force
    Start-Sleep -Seconds 1
}

Write-Host '=== 1/3 编译 Rust 核心（release） ==='
cargo build --release --manifest-path (Join-Path $root 'reader-core\Cargo.toml')
if ($LASTEXITCODE -ne 0) {
    Write-Error 'Rust 核心编译失败'
    exit 1
}

Write-Host '=== 2/3 dotnet publish（self-contained + WindowsAppSDKSelfContained） ==='
if (Test-Path $out) { Remove-Item $out -Recurse -Force }
dotnet publish (Join-Path $root 'ReaderApp\ReaderApp.csproj') `
    -c Release -r win-x64 --self-contained true `
    -p:Platform=x64 -p:WindowsPackageType=None -p:WindowsAppSDKSelfContained=true `
    -p:PublishSingleFile=false -o $out
if ($LASTEXITCODE -ne 0) {
    Write-Error 'dotnet publish 失败'
    exit 1
}

Write-Host '=== 3/3 检查原生库、补齐 VC++ 运行库并打包 zip ==='
if (-not (Test-Path (Join-Path $out 'reader_core.dll'))) {
    Copy-Item (Join-Path $root 'reader-core\target\release\reader_core.dll') $out -Force
}
if (-not (Test-Path (Join-Path $out 'ReaderApp.exe'))) {
    Write-Error '发布目录缺少 ReaderApp.exe'
    exit 1
}

# WinUI 3 依赖 VC++ 2015-2022 运行库；使用 app-local 方式随包携带，保证干净机器可运行。
$vcRuntime = @(
    'vcruntime140.dll', 'vcruntime140_1.dll',
    'msvcp140.dll', 'msvcp140_1.dll', 'msvcp140_2.dll',
    'msvcp140_atomic_wait.dll', 'msvcp140_codecvt_ids.dll',
    'concrt140.dll'
)
foreach ($name in $vcRuntime) {
    $source = Join-Path $env:SystemRoot "System32\$name"
    if (Test-Path $source) {
        Copy-Item $source $out -Force
    }
}

if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path (Join-Path $out '*') -DestinationPath $zip -CompressionLevel Optimal
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $zip)) {
    Write-Error '打包 zip 失败'
    exit 1
}

$size = [math]::Round((Get-Item $zip).Length / 1MB, 1)
Write-Host ''
Write-Host "发布完成：$out\ReaderApp.exe"
Write-Host "便携压缩包：$zip（$size MB）"
Write-Host '双击 ReaderApp.exe 即可运行；整个 ReaderApp-win-x64 文件夹需保持完整。'
exit 0
