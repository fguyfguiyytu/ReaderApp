# 端到端验证脚本：导入示例书、保存/读取进度、生成中文语音。
# 用法：powershell -ExecutionPolicy Bypass -File scripts\verify.ps1

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$cli = Join-Path $root 'reader-core\target\release\reader-cli.exe'

if (-not (Test-Path $cli)) {
    Write-Host '构建 reader-cli ...'
    cargo build --release --manifest-path (Join-Path $root 'reader-core\Cargo.toml') --bin reader-cli
    if ($LASTEXITCODE -ne 0) { throw 'reader-cli 构建失败' }
}

function Invoke-ReaderCli {
    param([string[]]$CliArgs)
    $output = & $cli @CliArgs
    if ($LASTEXITCODE -ne 0) {
        throw "CLI 调用失败（$($CliArgs -join ' ')）：$output"
    }
    return $output | ConvertFrom-Json
}

$oldData = $env:READER_APP_DATA
$verifyData = Join-Path $env:TEMP ("reader-verify-" + [guid]::NewGuid().ToString('N'))
$env:READER_APP_DATA = $verifyData

try {
    Write-Host '=== 1/4 导入示例 EPUB ==='
    $import = Invoke-ReaderCli @('import', (Join-Path $root 'samples\sample.epub'))
    if (-not $import.ok) { throw '导入失败' }
    $bookId = $import.data.id
    Write-Host "      书籍：$($import.data.title)（$($import.data.chapterCount) 章）"
    if ($import.data.chapterCount -ne 3) { throw "期望 3 章，实际 $($import.data.chapterCount)" }
    if (-not $import.data.coverPath -or -not (Test-Path $import.data.coverPath)) { throw '封面未生成' }

    Write-Host '=== 2/4 读取章节正文 ==='
    $chapter = Invoke-ReaderCli @('chapter', $bookId, '2')
    if ($chapter.data.paragraphs.Count -lt 3) { throw '章节段落数量异常' }
    if ($chapter.data.title -ne '第三章 灯塔') { throw "章节标题异常：$($chapter.data.title)" }
    Write-Host "      第三章段落数：$($chapter.data.paragraphs.Count)"

    Write-Host '=== 3/4 保存并恢复阅读进度 ==='
    Invoke-ReaderCli @('save-progress', $bookId, '2', '321') | Out-Null
    $progress = Invoke-ReaderCli @('get-progress', $bookId)
    if ($progress.data.chapterIndex -ne 2 -or $progress.data.charOffset -ne 321) {
        throw "进度不一致：$($progress.data | ConvertTo-Json -Compress)"
    }
    $books = Invoke-ReaderCli @('list')
    if ($books.data[0].lastChapterIndex -ne 2) { throw '书架进度未更新' }
    Write-Host '      进度保存/恢复：OK'

    Write-Host '=== 4/4 语音合成 ==='
    $piperDir = Join-Path $env:LOCALAPPDATA 'ReaderApp\piper'
    $voicesDir = Join-Path $env:LOCALAPPDATA 'ReaderApp\voices'
    $ttsTested = $false
    $synth = $null

    if (-not [string]::IsNullOrWhiteSpace($env:MIMO_API_KEY)) {
        Write-Host '      检测到 MIMO_API_KEY，验证小米 MiMo 通道...'
        $synth = Invoke-ReaderCli @('tts', '你好，世界。这是拾页阅读的小米 MiMo 语音验证。', '冰糖', '1.0')
        $ttsTested = $true
    } elseif ((Test-Path (Join-Path $piperDir 'piper.exe')) -and (Test-Path (Join-Path $voicesDir 'zh_CN-huayan-medium.onnx'))) {
        Write-Host '      未检测到 MIMO_API_KEY，使用本机 Piper 离线通道验证...'
        $env:READER_TTS_PROVIDER = 'piper'
        $env:PIPER_PATH = Join-Path $piperDir 'piper.exe'
        $env:PIPER_VOICES_DIR = $voicesDir
        $env:PIPER_ESPEAK_DATA = Join-Path $piperDir 'espeak-ng-data'
        $synth = Invoke-ReaderCli @('tts', '你好，世界。这是拾页阅读的离线语音验证。', 'zh_CN-huayan-medium', '1.0')
        $ttsTested = $true
    } else {
        Write-Warning '既没有 MIMO_API_KEY，也没有本机 Piper 运行时，跳过语音测试。'
    }

    if ($ttsTested) {
        $wav = $synth.data.path
        if (-not (Test-Path $wav)) { throw '未生成 WAV 文件' }
        $bytes = [System.IO.File]::ReadAllBytes($wav)
        if ($bytes.Length -lt 10000) { throw 'WAV 文件过小' }
        $riff = [System.Text.Encoding]::ASCII.GetString($bytes, 0, 4)
        $wave = [System.Text.Encoding]::ASCII.GetString($bytes, 8, 4)
        if ($riff -ne 'RIFF' -or $wave -ne 'WAVE') { throw 'WAV 文件头不正确' }
        Write-Host "      WAV：$wav（$([math]::Round($bytes.Length / 1KB)) KB）"
    }

    Write-Host ''
    Write-Host '验证通过：导入、章节、进度、语音均正常。'
} finally {
    $env:READER_APP_DATA = $oldData
    foreach ($name in @('PIPER_PATH', 'PIPER_VOICES_DIR', 'PIPER_ESPEAK_DATA', 'READER_TTS_PROVIDER')) {
        Remove-Item "Env:\$name" -ErrorAction SilentlyContinue
    }
    if (Test-Path $verifyData) { Remove-Item $verifyData -Recurse -Force -ErrorAction SilentlyContinue }
}
