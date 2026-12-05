# 发布 ReaderApp WebUI 便携包：dist\ReaderWeb-win-x64（含 reader-server.exe + 前端静态站点）
# 用法：powershell -ExecutionPolicy Bypass -File scripts\publish-web.ps1 [-Zip]`r`nparam([switch]$Zip)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$webDir = Join-Path $root 'web'
$distIndex = Join-Path $webDir 'dist\index.html'
$target = Join-Path $root 'dist\ReaderWeb-win-x64'
$zip = Join-Path $root 'dist\ReaderWeb-win-x64.zip'

Write-Host '=== 1/4 构建前端（如缺失） ==='
if (-not (Test-Path $distIndex)) {
    Push-Location $root
    try {
        npm --prefix web install
        if ($LASTEXITCODE -ne 0) { throw "npm install 失败（$LASTEXITCODE）" }
        npm --prefix web run build
        if ($LASTEXITCODE -ne 0) { throw "npm run build 失败（$LASTEXITCODE）" }
    }
    finally { Pop-Location }
}
if (-not (Test-Path $distIndex)) { throw '未找到 web\dist\index.html' }

Write-Host '=== 2/4 构建 reader-server ==='
$exe = Join-Path $root 'reader-server\target\release\reader-server.exe'
Push-Location $root
try {
    cargo build --release --manifest-path (Join-Path $root 'reader-server\Cargo.toml')
    if ($LASTEXITCODE -ne 0) { throw "cargo build 失败（$LASTEXITCODE）" }
}
finally { Pop-Location }
if (-not (Test-Path $exe)) { throw '未找到 reader-server.exe' }

Write-Host '=== 3/4 组装便携目录 ==='
if (Test-Path $target) { Remove-Item $target -Recurse -Force }
New-Item -ItemType Directory -Force -Path (Join-Path $target 'web\dist') | Out-Null
Copy-Item $exe (Join-Path $target 'reader-server.exe')
Copy-Item (Join-Path $webDir 'dist\*') (Join-Path $target 'web\dist') -Recurse -Force

# VC++ 运行库（Rust MSVC 目标默认动态链接 CRT；未安装运行库的机器需要 app-local）
$vcRuntime = @('vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll', 'concrt140.dll')
foreach ($dll in $vcRuntime) {
    $source = Join-Path $env:SystemRoot "System32\$dll"
    if (Test-Path $source) {
        Copy-Item $source (Join-Path $target $dll) -Force
    }
}

@'
@echo off
cd /d "%~dp0"
echo Starting ReaderApp WebUI server...
start "ReaderApp WebUI Server" /min "%~dp0reader-server.exe"
timeout /t 2 >nul
start "" "http://127.0.0.1:8757/"
echo.
echo Browser opened: http://127.0.0.1:8757/
echo Close the "ReaderApp WebUI Server" window to stop the service.
pause
'@ | Set-Content (Join-Path $target 'start-web.cmd') -Encoding OEM

@'
@echo off
taskkill /IM reader-server.exe /F >nul 2>nul
echo ReaderApp WebUI server stopped.
'@ | Set-Content (Join-Path $target 'stop-web.cmd') -Encoding OEM

@'
@echo off
cd /d "%~dp0"
set READER_WEB_HOST=0.0.0.0
echo Starting ReaderApp WebUI server (LAN enabled)...
echo Phones/tablets on the same LAN: open the http://<your-ip>:8757/ address printed in the server window.
start "ReaderApp WebUI Server (LAN)" /min "%~dp0reader-server.exe"
timeout /t 2 >nul
start "" "http://127.0.0.1:8757/"
echo.
echo LAN mode: check the server window for the LAN URL (http://<your-ip>:8757/).
pause
'@ | Set-Content (Join-Path $target 'start-web-lan.cmd') -Encoding OEM

Set-Content -Path (Join-Path $target 'README.txt') -Value @'
ReaderApp WebUI（浏览器版）
===========================

1. 电脑本机使用：双击 start-web.cmd → 自动启动本地服务并打开 http://127.0.0.1:8757/
2. 手机/平板（同一局域网）使用：双击 start-web-lan.cmd → 服务窗口会打印 http://<本机IP>:8757/，
   在手机浏览器打开该地址即可；也可在手机上「添加到主屏幕」当应用用。
3. 停止：关闭服务窗口，或双击 stop-web.cmd。

说明：
- 服务和桌面版共用同一个数据库（%LOCALAPPDATA%\ReaderApp\reader.db），书架/进度/书签/朗读设置互通。
- 默认只监听 127.0.0.1；start-web-lan.cmd 会监听 0.0.0.0 供局域网访问，请只在可信网络使用；
  首次运行 Windows 防火墙可能会询问是否允许，选择“专用网络”即可。
- 每次启动生成随机访问令牌注入页面，第三方网站无法调用本地 API。
- API Key 仍以 Windows DPAPI 加密保存在本机数据库，页面只显示“已配置”。
- 需要朗读功能时：请在桌面版「朗读设置」或 WebUI「朗读设置」里配置 MiMo Key，或安装 Piper 离线语音。
'@ -Encoding UTF8

Write-Host '=== 4/4 打包 zip ==='
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path (Join-Path $target '*') -DestinationPath $zip -Force

$sizeMb = [math]::Round((Get-Item $zip).Length / 1MB, 1)
Write-Host ''
Write-Host "发布完成：$(Join-Path $target 'reader-server.exe')"
Write-Host "便携压缩包：$zip（$sizeMb MB）"
Write-Host '双击 start-web.cmd即可在浏览器使用。'
