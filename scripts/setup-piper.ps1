# 安装 Piper 离线朗读运行时与中文语音模型到 %LOCALAPPDATA%\ReaderApp
# 用法：
#   powershell -ExecutionPolicy Bypass -File scripts\setup-piper.ps1
# 若已存在则跳过下载。

$ErrorActionPreference = 'Stop'

$appData = Join-Path $env:LOCALAPPDATA 'ReaderApp'
$piperDir = Join-Path $appData 'piper'
$voicesDir = Join-Path $appData 'voices'
$piperExe = Join-Path $piperDir 'piper.exe'
$voiceName = 'zh_CN-huayan-medium'

New-Item -ItemType Directory -Force -Path $piperDir, $voicesDir | Out-Null

if (-not (Test-Path $piperExe)) {
    Write-Host '[1/2] 下载 Piper 运行时（约 22 MB）...'
    $zipUrl = 'https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_windows_amd64.zip'
    $zipPath = Join-Path $env:TEMP 'piper_windows_amd64.zip'
    $downloaded = $false
    try {
        curl.exe -L --fail --retry 3 --retry-delay 2 -o $zipPath $zipUrl
        $downloaded = (Test-Path $zipPath) -and ((Get-Item $zipPath).Length -gt 10MB)
    } catch {
        Write-Warning "curl 下载失败：$($_.Exception.Message)"
    }
    if (-not $downloaded) {
        try {
            Invoke-WebRequest $zipUrl -OutFile $zipPath -TimeoutSec 600
            $downloaded = $true
        } catch {
            throw "无法下载 Piper 运行时。请手动下载 $zipUrl 并解压到 $piperDir（需包含 piper.exe、onnxruntime.dll、espeak-ng-data）。"
        }
    }

    Write-Host '      解压 Piper ...'
    $extractDir = Join-Path $appData '_piper_extract'
    if (Test-Path $extractDir) { Remove-Item $extractDir -Recurse -Force }
    Expand-Archive -Path $zipPath -DestinationPath $extractDir -Force
    $inner = Join-Path $extractDir 'piper'
    if (-not (Test-Path (Join-Path $inner 'piper.exe'))) {
        $inner = $extractDir
    }
    Copy-Item (Join-Path $inner '*') $piperDir -Recurse -Force
    Remove-Item $extractDir -Recurse -Force
    Write-Host "      Piper 已安装到 $piperDir"
} else {
    Write-Host "[1/2] Piper 运行时已存在：$piperExe"
}

$voiceBase = "https://hf-mirror.com/rhasspy/piper-voices/resolve/main/zh/zh_CN/huayan/medium/$voiceName"
$voiceFallbacks = @(
    $voiceBase,
    "https://huggingface.co/rhasspy/piper-voices/resolve/main/zh/zh_CN/huayan/medium/$voiceName"
)

$voiceOk = (Test-Path (Join-Path $voicesDir "$voiceName.onnx")) -and
           (Test-Path (Join-Path $voicesDir "$voiceName.onnx.json")) -and
           ((Get-Item (Join-Path $voicesDir "$voiceName.onnx")).Length -gt 30MB)

if (-not $voiceOk) {
    Write-Host '[2/2] 下载中文语音模型（约 60 MB）...'
    foreach ($baseUrl in $voiceFallbacks) {
        try {
            foreach ($ext in @('.onnx', '.onnx.json')) {
                $target = Join-Path $voicesDir "$voiceName$ext"
                if (-not (Test-Path $target) -or (Get-Item $target).Length -lt 1000) {
                    Write-Host "      $baseUrl$ext"
                    Invoke-WebRequest "$baseUrl$ext" -OutFile $target -TimeoutSec 900
                }
            }
            if ((Get-Item (Join-Path $voicesDir "$voiceName.onnx")).Length -gt 30MB) {
                $voiceOk = $true
                break
            }
        } catch {
            Write-Warning "语音下载失败：$($_.Exception.Message)"
        }
    }
    if (-not $voiceOk) {
        throw "无法下载中文语音模型。请从 hf-mirror.com/rhasspy/piper-voices 手动下载 zh_CN-huayan-medium.onnx(.json) 到 $voicesDir。"
    }
    Write-Host "      语音已安装到 $voicesDir"
} else {
    Write-Host "[2/2] 中文语音模型已存在：$voicesDir\$voiceName.onnx"
}

Write-Host ''
Write-Host 'Piper 离线朗读已安装（作为 MiMo 不可用时的备用通道）。'
Write-Host '默认朗读通道仍是小米 MiMo；可在应用阅读页「朗读设置」中切换到 Piper。'
Write-Host "运行时：$piperExe"
Write-Host "语音：  $(Join-Path $voicesDir "$voiceName.onnx")"
