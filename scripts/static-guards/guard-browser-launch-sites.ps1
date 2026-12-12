# 守卫：Tauri 命令层禁止拉起浏览器。
#
# 目的：浏览器只能由模型侧工具（browser-tools）的 ensure_running() 启动。命令层
# 是前端可调入口，一旦调用 ensure_running()，用户点开面板就会重新开机，产生
# 「没人用却有 about:blank」，属于用户可见故障。
#
# 判定：扫描 src-tauri/src 下所有 .rs 文件里的 `.ensure_running(` 调用点，出现即失败。
# 模型侧入口在 src-tauri/crates/browser-tools，不在扫描范围内；单测同理。

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Set-Location $repoRoot

$scanRoot = "src-tauri/src"
$pattern = [regex]'\.ensure_running\s*\('

$violations = @()
foreach ($file in Get-ChildItem -Path $scanRoot -Recurse -File -Filter *.rs) {
    $text = Get-Content $file.FullName -Raw
    if ([string]::IsNullOrEmpty($text)) { continue }

    foreach ($match in $pattern.Matches($text)) {
        $relative = ($file.FullName.Substring($repoRoot.Length + 1) -replace '\\', '/')
        $lineNo = ($text.Substring(0, $match.Index) -split "`n").Count
        $violations += "${relative}:${lineNo}"
    }
}

if ($violations.Count -gt 0) {
    Write-Host "命令层出现了浏览器拉起入口（ensure_running）："
    $violations | Sort-Object | ForEach-Object { Write-Host "  $_" }
    throw "Static guard failed：前端可调的命令层必须只用 try_get_running()，绝不能拉起浏览器；只有 browser-tools 的模型工具可以调用 ensure_running()。"
}

Write-Host "[ok] 命令层未出现 ensure_running() 调用点"
