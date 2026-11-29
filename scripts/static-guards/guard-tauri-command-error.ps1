# 守卫 R6：禁止新增 `Result<_, String>` 出现在 #[tauri::command] 的返回类型上。
#
# 目的：跨 Tauri 边界必须返回结构化错误枚举，调用方靠字段判断该重试还是该提示，
# 而不是解析错误文案。文案会变，字段不会。
#
# 存量 393 处（2026-11-29 实测），逐条落在 .github/guards/tauri-command-string-error-allowlist.txt：
#   <相对路径>::<函数名>
# 清单只许减不许增。
#
# 用法：
#   pwsh -File scripts/static-guards/guard-tauri-command-error.ps1          # 比对，违规即红
#   pwsh -File scripts/static-guards/guard-tauri-command-error.ps1 -Update  # 重新生成清单
#
# 允许清单只在迁移存量时用 -Update 下调；往上加必须在提交正文说明理由。

param(
    [switch]$Update
)

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Set-Location $repoRoot

$allowlistPath = ".github/guards/tauri-command-string-error-allowlist.txt"
$scanRoot = "src-tauri/src"

# 从文件里提取所有 #[tauri::command] 修饰的函数：名字、起始行、返回类型文本
function Get-TauriCommandReturnTypes {
    param([string]$Path)

    $lines = Get-Content $Path -Encoding utf8
    $found = @()

    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -notmatch '#\[tauri::command\b') { continue }

        $fnName = $null
        $sigLines = @()
        $depth = 0
        $collecting = $false

        $last = [Math]::Min($i + 60, $lines.Count - 1)
        for ($j = $i + 1; $j -le $last; $j++) {
            $line = $lines[$j]

            if (-not $fnName) {
                if ($line -match '^\s*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)') {
                    $fnName = $Matches[1]
                    $collecting = $true
                    $sigLines += $line
                    $depth += ([regex]::Matches($line, '\(')).Count
                    $depth -= ([regex]::Matches($line, '\)')).Count
                }
                continue
            }

            if ($collecting) {
                $sigLines += $line
                $depth += ([regex]::Matches($line, '\(')).Count
                $depth -= ([regex]::Matches($line, '\)')).Count

                # 参数列表闭合后遇到函数体开括号或分号，签名结束
                if ($depth -le 0 -and $line -match '[\{;]\s*$') { break }
            }
        }

        if (-not $fnName) { continue }

        $sig = ($sigLines -join "`n")
        $sig = $sig -replace '\{\s*$', ''
        $sig = $sig -replace ';\s*$', ''

        $returnType = $null
        if ($sig -match '(?s)->\s*(.+)$') { $returnType = $Matches[1] }

        $found += [pscustomobject]@{
            Name       = $fnName
            Line       = $i + 1
            ReturnType = $returnType
        }
    }

    return $found
}

$files = Get-ChildItem -Path $scanRoot -Recurse -Filter *.rs
$hits = @()

foreach ($file in $files) {
    $relative = Resolve-Path -Relative $file.FullName
    $relative = $relative -replace '^\.\\', '' -replace '\\', '/'

    foreach ($cmd in Get-TauriCommandReturnTypes -Path $file.FullName) {
        if ([string]::IsNullOrWhiteSpace($cmd.ReturnType)) { continue }
        if ($cmd.ReturnType -match '(?s)Result<.*,\s*String\s*>') {
            $hits += [pscustomobject]@{
                Key  = "$relative::$($cmd.Name)"
                Line = $cmd.Line
            }
        }
    }
}

if ($Update) {
    $sorted = $hits.Key | Sort-Object -Unique
    $header = @(
        '# #[tauri::command] 返回 Result<_, String> 的存量豁免清单（R6 守卫依据）',
        '#',
        '# 规则：只许减，不许增。新写的命令必须返回结构化错误枚举。',
        '# 迁移一个命令时删掉对应行，并在提交正文说明迁到了哪个错误类型。',
        '#',
        "# 当前条数：$($sorted.Count)",
        ''
    )
    $content = ($header -join "`n") + ($sorted -join "`n") + "`n"
    Set-Content -Path $allowlistPath -Value $content -Encoding utf8 -NoNewline
    Write-Host "已写入 $allowlistPath：$($sorted.Count) 条"
    exit 0
}

if (-not (Test-Path $allowlistPath)) {
    throw "找不到豁免清单 $allowlistPath。首次落地请先跑：pwsh -File scripts/static-guards/guard-tauri-command-error.ps1 -Update"
}

$allowlist = @{}
foreach ($line in Get-Content $allowlistPath -Encoding utf8) {
    $trimmed = $line.Trim()
    if ([string]::IsNullOrWhiteSpace($trimmed)) { continue }
    if ($trimmed.StartsWith("#")) { continue }
    $allowlist[$trimmed] = $true
}

$violations = @()
$current = @{}
foreach ($hit in $hits) {
    $current[$hit.Key] = $true
    if (-not $allowlist.ContainsKey($hit.Key)) {
        $violations += "$($hit.Key)（第 $($hit.Line) 行）"
    }
}

if ($violations.Count -gt 0) {
    Write-Host "以下 #[tauri::command] 新返回了 Result<_, String>："
    $violations | Sort-Object | ForEach-Object { Write-Host "  $_" }
    throw "Static guard failed (R6)：跨 Tauri 边界的错误必须是结构化枚举。改返回类型，或确实要沿用旧形态时在提交正文说明理由并跑 -Update。"
}

$removed = @()
foreach ($key in $allowlist.Keys) {
    if (-not $current.ContainsKey($key)) { $removed += $key }
}
if ($removed.Count -gt 0) {
    Write-Host "提示：以下条目已不再返回 Result<_, String>，建议在同一次提交里从清单删掉（不失败）："
    $removed | Sort-Object | ForEach-Object { Write-Host "  $_" }
}

Write-Host "[ok] #[tauri::command] 的 Result<_, String> 未超出豁免清单（当前 $($current.Count) 条 / 清单 $($allowlist.Count) 条）"
