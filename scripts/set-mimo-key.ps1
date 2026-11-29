# 将小米 MiMo API Key 写入当前用户的环境变量 MIMO_API_KEY。
# 用法：
#   powershell -ExecutionPolicy Bypass -File scripts\set-mimo-key.ps1
# 或：
#   powershell -ExecutionPolicy Bypass -File scripts\set-mimo-key.ps1 -Key "sk-..."
# 注意：写入后需要重新打开终端 / 重启应用才会生效。

param([string]$Key = '')

$ErrorActionPreference = 'Stop'

if ([string]::IsNullOrWhiteSpace($Key)) {
    $secure = Read-Host -AsSecureString '请输入小米 MiMo API Key（输入内容不会回显）'
    $bstr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure)
    try {
        $Key = [Runtime.InteropServices.Marshal]::PtrToStringAuto($bstr)
    } finally {
        [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr)
    }
}

$Key = $Key.Trim()
if ([string]::IsNullOrWhiteSpace($Key)) {
    throw 'API Key 为空，未写入。'
}

[Environment]::SetEnvironmentVariable('MIMO_API_KEY', $Key, 'User')
$masked = if ($Key.Length -le 8) { '****' } else { $Key.Substring(0, 4) + '...' + $Key.Substring($Key.Length - 4) }
Write-Host "已写入用户环境变量 MIMO_API_KEY（$masked）。"
Write-Host '请关闭并重新打开终端，然后重新启动拾页阅读，朗读通道即可使用 MiMo。'
