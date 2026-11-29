# 守卫 R1：禁止往 main.rs 里新增 include!()。
#
# 目的：main.rs 是单个编译单元，每加一条 include!()，所有增量修改都要重编全量后端。
# 新增功能域应建为 workspace member，而不是继续拼进这个单元。
#
# 判定：main.rs 中出现的 include! 目标必须全部在 .github/guards/include-allowlist.txt 里。
# 清单只许减不许增；减少时在同一次提交里删掉清单对应行。

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Set-Location $repoRoot

$mainPath = "src-tauri/src/main.rs"
$allowlistPath = ".github/guards/include-allowlist.txt"

if (-not (Test-Path $mainPath)) { throw "找不到 $mainPath" }
if (-not (Test-Path $allowlistPath)) { throw "找不到 $allowlistPath" }

$allowlist = @{}
foreach ($line in Get-Content $allowlistPath -Encoding utf8) {
    $trimmed = $line.Trim()
    if ([string]::IsNullOrWhiteSpace($trimmed)) { continue }
    if ($trimmed.StartsWith("#")) { continue }
    $allowlist[$trimmed] = $true
}

$text = Get-Content $mainPath -Raw
$current = @{}
$violations = @()

foreach ($match in [regex]::Matches($text, 'include!\s*\(\s*"([^"]+)"\s*\)')) {
    $target = $match.Groups[1].Value
    $lineNo = ($text.Substring(0, $match.Index) -split "`n").Count
    $current[$target] = $true

    if (-not $allowlist.ContainsKey($target)) {
        $violations += "src-tauri/src/main.rs`:$lineNo : include!(`"$target`") 不在豁免清单里"
    }
}

# 非字面量的 include!（如 include!(concat!(...))）无法审计，一律视为违规
foreach ($match in [regex]::Matches($text, 'include!\s*\(')) {
    $rest = $text.Substring($match.Index + $match.Length).TrimStart()
    if (-not $rest.StartsWith('"')) {
        $lineNo = ($text.Substring(0, $match.Index) -split "`n").Count
        $violations += "src-tauri/src/main.rs`:$lineNo : include! 的参数不是字面量路径，守卫无法审计"
    }
}

if ($violations.Count -gt 0) {
    Write-Host "main.rs 里出现了未批准的 include!()："
    $violations | Sort-Object | ForEach-Object { Write-Host "  $_" }
    throw "Static guard failed (R1)：禁止往 main.rs 新增 include!()。新增功能域请建独立 workspace member；确实要加，先在同一次提交里把目标路径写进 $allowlistPath 并在提交正文说明理由。"
}

$removed = @()
foreach ($target in $allowlist.Keys) {
    if (-not $current.ContainsKey($target)) { $removed += $target }
}
if ($removed.Count -gt 0) {
    Write-Host "提示：以下清单条目在 main.rs 里已不存在，建议在同一次提交里从 $allowlistPath 删掉（不失败）："
    $removed | Sort-Object | ForEach-Object { Write-Host "  $_" }
}

Write-Host "[ok] main.rs 的 include!() 未超出豁免清单（当前 $($current.Count) 条 / 清单 $($allowlist.Count) 条）"
