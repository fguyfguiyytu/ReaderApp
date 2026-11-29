# 构建拾页阅读：Rust cdylib + WinUI 3 应用
# 用法：powershell -ExecutionPolicy Bypass -File scripts\build.ps1

$ErrorActionPreference = 'Continue'
$root = Split-Path $PSScriptRoot -Parent

# 若应用正在运行，先结束进程，避免 ReaderApp.exe 被锁定导致复制失败。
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

Write-Host '=== 2/3 编译 WinUI 3 应用 ==='
dotnet build (Join-Path $root 'ReaderApp\ReaderApp.csproj') -c Debug -p:Platform=x64
if ($LASTEXITCODE -ne 0) {
    Write-Error 'WinUI 3 应用编译失败'
    exit 1
}

Write-Host '=== 3/3 复制原生 DLL ==='
$outDir = Join-Path $root 'ReaderApp\bin\x64\Debug\net8.0-windows10.0.19041.0'
$dllSource = Join-Path $root 'reader-core\target\release\reader_core.dll'
if (-not (Test-Path $dllSource)) {
    Write-Error "找不到 $dllSource"
    exit 1
}
Copy-Item $dllSource $outDir -Force
if ($LASTEXITCODE -ne 0 -or -not (Test-Path (Join-Path $outDir 'reader_core.dll'))) {
    Write-Error '复制 reader_core.dll 失败'
    exit 1
}

Write-Host ''
Write-Host "构建完成：$outDir\ReaderApp.exe"
Write-Host '首次使用请先设置 MIMO_API_KEY（默认朗读通道），或运行 scripts\setup-piper.ps1 使用离线 Piper。'
exit 0
