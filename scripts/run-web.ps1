# 启动 ReaderApp WebUI
# 用法：powershell -ExecutionPolicy Bypass -File scripts\run-web.ps1
# 作用：检查/构建前端 web/dist → 编译（如缺失）并后台启动 reader-server → 打开浏览器

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$webDir = Join-Path $root 'web'
$distIndex = Join-Path $webDir 'dist\index.html'

# 1. 前端静态站点不存在时先安装依赖并构建。
if (-not (Test-Path $distIndex)) {
    Write-Host '未找到 web/dist/index.html，正在安装前端依赖并构建…'
    Push-Location $root
    try {
        npm --prefix web install
        if ($LASTEXITCODE -ne 0) {
            throw "npm install 失败（退出码 $LASTEXITCODE）"
        }
        npm --prefix web run build
        if ($LASTEXITCODE -ne 0) {
            throw "npm run build 失败（退出码 $LASTEXITCODE）"
        }
    }
    finally {
        Pop-Location
    }
}
if (-not (Test-Path $distIndex)) {
    throw '前端构建完成，但仍未找到 web\dist\index.html'
}

# 2. Rust 服务可执行文件不存在时先编译。
$exe = Join-Path $root 'reader-server\target\release\reader-server.exe'
if (-not (Test-Path $exe)) {
    Write-Host '未找到 reader-server.exe，正在编译 Rust 服务…'
    cargo build --release --manifest-path (Join-Path $root 'reader-server\Cargo.toml')
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build 失败（退出码 $LASTEXITCODE）"
    }
}
if (-not (Test-Path $exe)) {
    throw '编译完成，但仍未找到 reader-server\target\release\reader-server.exe'
}

# 3. 后台启动服务（工作目录设为仓库根，便于定位 web/dist 与数据库），然后打开浏览器。
$port = if ($env:READER_WEB_PORT -and $env:READER_WEB_PORT.Trim() -ne '') { $env:READER_WEB_PORT.Trim() } else { '8757' }
$url = "http://127.0.0.1:$port/"
Start-Process -FilePath $exe -WorkingDirectory $root
Start-Sleep -Milliseconds 900
Start-Process $url
Write-Host "ReaderApp WebUI 已启动：$url"
Write-Host '提示：关闭弹出的服务控制台窗口即可停止服务。'
