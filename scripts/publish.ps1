# 发布可移植版本：自包含 .NET 运行时 + Windows App SDK，输出到 dist\ReaderApp-win-x64
# 用法：powershell -ExecutionPolicy Bypass -File scripts\publish.ps1 [-Zip]
#   默认只更新 dist\ReaderApp-win-x64 目录（覆盖即用）；-Zip 才额外生成压缩包。
param([switch]$Zip)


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

Write-Host '=== 3/4 复制浏览器版静态站点（应用内 WebUI） ==='
$webDist = Join-Path $root 'web\dist'
if (-not (Test-Path (Join-Path $webDist 'index.html'))) {
    Write-Host '未找到 web\dist/index.html，正在构建前端…'
    Push-Location $root
    try {
        npm --prefix web install
        npm --prefix web run build
    }
    finally {
        Pop-Location
    }
}
if (Test-Path (Join-Path $webDist 'index.html')) {
    $targetWeb = Join-Path $out 'web\dist'
    New-Item -ItemType Directory -Force -Path $targetWeb | Out-Null
    Copy-Item (Join-Path $webDist '*') $targetWeb -Recurse -Force
}
else {
    Write-Warning '未找到 web/dist：应用内「浏览器版」将提示缺少静态站点。'
}

Write-Host '=== 4/4 检查原生库并补齐 VC++ 运行库 ==='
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

if ($Zip) {
    if (Test-Path $zip) { Remove-Item $zip -Force }
    Compress-Archive -Path (Join-Path $out '*') -DestinationPath $zip -CompressionLevel Optimal
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path $zip)) {
        Write-Error '打包 zip 失败'
        exit 1
    }
    $size = [math]::Round((Get-Item $zip).Length / 1MB, 1)
    Write-Host "便携压缩包：$zip（$size MB）"
}
else {
    Write-Host '（已跳过 zip：dist\ReaderApp-win-x64 目录即为可用版本，双击 ReaderApp.exe 启动；需要压缩包时加 -Zip）'
}
Write-Host ''
Write-Host "发布完成：$out\ReaderApp.exe"
Write-Host '双击 ReaderApp.exe（或桌面快捷方式）即可运行；整个 ReaderApp-win-x64 文件夹需保持完整。'
exit 0
