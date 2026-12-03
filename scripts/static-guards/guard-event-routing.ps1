# 守卫：窗口事件投递必须走 window-event-routing 的受众表。
#
# 目的：Rust 侧每处事件投递都要声明「谁需要」。裸 emit 是广播，会把事件推给
# 所有窗口、唤醒隐藏窗口；这类调用点一旦新增就静默退回广播，前面已改造的批次
# 会一点点被抵消。守卫让「新加一处裸 emit」在 CI 上直接变红。
#
# 判定：扫描 src-tauri/src 与 src-tauri/crates（路由 crate 自身除外）里所有
# `.emit(` 与 `.emit_to(` 调用点，取「文件::第一个实参」作为键，键必须在
# .github/guards/event-routing-baseline.txt 里。
#   - 键不在基线 → 失败，指名文件:行号，要求改走 emit_to_audience 并声明受众。
#   - 基线键已不存在 → 也失败，要求在同一次提交里删掉该行（基线只许减不许增）。
#     只减不增是为了让基线真的会缩：留着过期条目，同一个键被重新加回来时守卫会
#     认它「已在基线内」而放行。
#
# 基线缺失时脚本会按当前状态建档并退出 0，仅用于首次落地。

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Set-Location $repoRoot

$baselinePath = ".github/guards/event-routing-baseline.txt"
$scanRoots = @("src-tauri/src", "src-tauri/crates")
# 路由 crate 是唯一允许直接 emit / emit_to 的地方，它就是投递本身。
$routingCratePrefix = "src-tauri/crates/window-event-routing/"
$callPattern = [regex]'\.emit(?:_to)?\s*\('

# 取调用的第一个实参原文。只认双引号字符串（Rust 的单引号是生命周期标记，
# 当成字符串会让 `&'static` 之后的内容被整段吞掉），并跟踪 () [] {} 深度，
# 使多行调用与嵌套表达式都能取全。
function Get-FirstArgumentText {
    param([string]$text, [int]$openParen)

    $depth = 0
    $inString = $false
    # 从括号后面开始取：openParen 指向 `(` 本身
    $i = $openParen + 1
    $sb = New-Object System.Text.StringBuilder

    while ($i -lt $text.Length) {
        $c = $text[$i]

        if ($inString) {
            if ($c -eq '\') {
                [void]$sb.Append($c)
                $i++
                if ($i -lt $text.Length) { [void]$sb.Append($text[$i]) }
                $i++
                continue
            }
            if ($c -eq '"') { $inString = $false }
            [void]$sb.Append($c)
            $i++
            continue
        }

        if ($c -eq '"') {
            $inString = $true
            [void]$sb.Append($c)
            $i++
            continue
        }
        if ($c -eq '(' -or $c -eq '[' -or $c -eq '{') {
            $depth++
            [void]$sb.Append($c)
            $i++
            continue
        }
        if ($c -eq ')' -or $c -eq ']' -or $c -eq '}') {
            if ($depth -eq 0) { return $sb.ToString() }
            $depth--
            [void]$sb.Append($c)
            $i++
            continue
        }
        if ($c -eq ',' -and $depth -eq 0) { return $sb.ToString() }

        [void]$sb.Append($c)
        $i++
    }

    return $sb.ToString()
}

$files = @()
foreach ($root in $scanRoots) {
    if (-not (Test-Path $root)) { continue }
    $files += Get-ChildItem -Path $root -Recurse -File -Filter *.rs
}

# 键 → 首个命中位置，用于报错时指名文件:行号
$found = @{}
$order = New-Object System.Collections.Generic.List[string]

foreach ($file in $files) {
    $relative = ($file.FullName.Substring($repoRoot.Length + 1) -replace '\\', '/')
    if ($relative.StartsWith($routingCratePrefix)) { continue }

    $text = Get-Content $file.FullName -Raw
    if ([string]::IsNullOrEmpty($text)) { continue }

    foreach ($match in $callPattern.Matches($text)) {
        $openParen = $match.Index + $match.Length - 1
        $argument = (Get-FirstArgumentText -text $text -openParen $openParen) -replace '\s+', ' '
        $argument = $argument.Trim()
        $key = "${relative}::${argument}"
        $lineNo = ($text.Substring(0, $match.Index) -split "`n").Count
        if (-not $found.ContainsKey($key)) {
            $found[$key] = "${relative}:${lineNo}"
            $order.Add($key)
        }
    }
}

if (-not (Test-Path $baselinePath)) {
    $header = @(
        "# 事件投递基线：这里列出的调用点仍是裸 emit / emit_to，尚未走 window-event-routing 的受众表。",
        "# 格式：<相对仓库根的路径>::<第一个实参>",
        "# 只许减不许增：迁移一处就删掉对应行；新增裸 emit 会被 guard-event-routing.ps1 拦下。"
    )
    $body = $order | Sort-Object
    Set-Content -Path $baselinePath -Value ($header + $body) -Encoding utf8
    Write-Host "[bootstrap] 基线不存在，已按当前状态建档：$baselinePath（$($found.Count) 条）"
    Write-Host "请复核后提交；此后该文件只许减不许增。"
    exit 0
}

$baseline = @{}
foreach ($line in Get-Content $baselinePath -Encoding utf8) {
    $trimmed = $line.Trim()
    if ([string]::IsNullOrWhiteSpace($trimmed)) { continue }
    if ($trimmed.StartsWith("#")) { continue }
    $baseline[$trimmed] = $true
}

$violations = @()
foreach ($key in $order) {
    if (-not $baseline.ContainsKey($key)) {
        $violations += "$($found[$key]) : 事件投递未声明受众（$key）"
    }
}

$stale = @()
foreach ($key in $baseline.Keys) {
    if (-not $found.ContainsKey($key)) { $stale += $key }
}

if ($violations.Count -gt 0) {
    Write-Host "出现了没走受众表的事件投递："
    $violations | Sort-Object | ForEach-Object { Write-Host "  $_" }
    throw "Static guard failed：事件投递必须定向。请改走 window_event_routing::emit_to_audience，并在 crates/window-event-routing 的事件表里声明受众；确实要保留广播，先在同一次提交里把该键写进 $baselinePath 并在提交正文说明理由。"
}

if ($stale.Count -gt 0) {
    Write-Host "基线里有已经消失的条目（多半是刚迁移完）："
    $stale | Sort-Object | ForEach-Object { Write-Host "  $_" }
    throw "Static guard failed：请在同一次提交里从 $baselinePath 删掉这些行。基线只许减不许增，留着过期条目会让同一个键被重新加回来时蒙混过关。"
}

Write-Host "[ok] 事件投递 $($found.Count) 处，全部在基线内或已走受众表（基线 $($baseline.Count) 条）"
