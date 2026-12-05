# 编译 Windows 安装包（Inno Setup 6）。
# 前置：先运行 scripts\publish.ps1 生成 dist\ReaderApp-win-x64，并安装 Inno Setup 6。
# 用法：
#   powershell -ExecutionPolicy Bypass -File scripts\publish-installer.ps1
#   powershell -ExecutionPolicy Bypass -File scripts\publish-installer.ps1 -Version 1.0.2

param(
    [string]$Version = '',
    [string]$SourceDir = '',
    [string]$IsccPath = ''
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$iss = Join-Path $root 'installer\ReaderApp.iss'

if (-not (Test-Path $iss)) { throw "找不到安装脚本：$iss" }

if (-not $Version) {
    $csproj = Get-Content (Join-Path $root 'ReaderApp\ReaderApp.csproj') -Raw
    $m = [regex]::Match($csproj, '<Version>\s*([0-9]+(\.[0-9]+)*)\s*</Version>')
    if (-not $m.Success) { throw '无法从 ReaderApp.csproj 读取 <Version>' }
    $Version = $m.Groups[1].Value
}

if (-not $SourceDir) { $SourceDir = Join-Path $root 'dist\ReaderApp-win-x64' }
if (-not (Test-Path (Join-Path $SourceDir 'ReaderApp.exe'))) {
    throw "发布目录缺少 ReaderApp.exe：$SourceDir`n请先运行 scripts\publish.ps1"
}

if (-not $IsccPath) {
    $candidates = @(
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
        (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe'),
        (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe')
    )
    $IsccPath = $candidates | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
    if (-not $IsccPath) {
        $cmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
        if ($cmd) { $IsccPath = $cmd.Source }
    }
    if (-not $IsccPath) {
        throw '未找到 ISCC.exe。请安装 Inno Setup 6（winget install JRSoftware.InnoSetup），或用 -IsccPath 指定。'
    }
}

$lang = Join-Path (Split-Path $IsccPath -Parent) 'Languages\ChineseSimplified.isl'
if (-not (Test-Path $lang)) {
    Write-Warning '缺少简体中文语言包 Languages\ChineseSimplified.isl，安装界面可能回退为英文。'
}

$outDir = Join-Path $root 'dist'
Write-Host "版本：$Version"
Write-Host "源目录：$SourceDir"
Write-Host "编译器：$IsccPath"

& $IsccPath "/DMyAppVersion=$Version" "/DMySourceDir=$SourceDir" "/DMyOutputDir=$outDir" $iss
if ($LASTEXITCODE -ne 0) { throw "Inno Setup 编译失败（exit $LASTEXITCODE）" }

$exe = Join-Path $outDir "ReaderApp-Setup-x64-$Version.exe"
if (-not (Test-Path $exe)) { throw "未生成安装包：$exe" }

$size = [math]::Round((Get-Item $exe).Length / 1MB, 1)
Write-Host ''
Write-Host "安装包：$exe（$size MB）"

# 同步更新校验文件（若便携版 zip 也存在）
$zip = Join-Path $outDir 'ReaderApp-win-x64.zip'
$sums = Join-Path $outDir 'SHA256SUMS.txt'
$lines = @()
if (Test-Path $zip) {
    $lines += "$((Get-FileHash $zip -Algorithm SHA256).Hash.ToLower())  ReaderApp-win-x64.zip"
}
$lines += "$((Get-FileHash $exe -Algorithm SHA256).Hash.ToLower())  ReaderApp-Setup-x64-$Version.exe"
Set-Content -Path $sums -Value ($lines -join "`n") -Encoding ascii
Write-Host "校验文件：$sums"
exit 0
