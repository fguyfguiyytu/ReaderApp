# 在桌面创建“拾页阅读”快捷方式（指向便携版 exe，使用 exe 内嵌图标）
# 用法：powershell -ExecutionPolicy Bypass -File scripts\create-desktop-shortcut.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent

$candidates = @(
    (Join-Path $root 'dist\ReaderApp-win-x64\ReaderApp.exe'),
    (Join-Path $root 'ReaderApp\bin\x64\Debug\net8.0-windows10.0.19041.0\ReaderApp.exe')
)
$exe = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $exe) {
    throw '未找到 ReaderApp.exe，请先运行 scripts\publish.ps1 或 scripts\build.ps1'
}

$desktop = [Environment]::GetFolderPath('Desktop')
$shortcutPath = Join-Path $desktop '拾页阅读.lnk'

$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($shortcutPath)
$shortcut.TargetPath = $exe
$shortcut.WorkingDirectory = Split-Path $exe -Parent
$shortcut.IconLocation = "$exe,0"
$shortcut.Description = '拾页阅读 - Windows EPUB 阅读器'
$shortcut.WindowStyle = 1
$shortcut.Save()

if (-not (Test-Path $shortcutPath)) {
    throw "快捷方式创建失败：$shortcutPath"
}

Write-Host "桌面快捷方式已创建：$shortcutPath"
Write-Host "目标：$exe"
Write-Host '如果移动了 ReaderApp-win-x64 文件夹，请重新运行本脚本更新快捷方式。'
