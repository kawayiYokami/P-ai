# 守卫 R4：禁止新建 utils / common / helpers 文件或目录。
#
# 目的：文件路径是检索阶段唯一不读正文就能判断归属的信号。名为 utils 的目录
# 等于把「什么都往里放」写进结构里，谁都能加，加完没人知道该去哪找。
#
# 当前存量是 0，因此没有豁免清单：出现即失败。

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Set-Location $repoRoot

$scanRoot = "src-tauri"
if (-not (Test-Path $scanRoot)) { throw "找不到目录：$scanRoot" }

$forbidden = '^(utils|common|helpers)($|[._-])'
$violations = @()
$scanned = 0

$items = Get-ChildItem -Path $scanRoot -Recurse -Force -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -notmatch '[\\/](target|target-tests|target-ci|target-release)([\\/]|$)' }

foreach ($item in $items) {
    $scanned++
    if ($item.Name -match $forbidden) {
        $relative = Resolve-Path -Relative $item.FullName
        $kind = if ($item.PSIsContainer) { "目录" } else { "文件" }
        $violations += "$relative （$kind）"
    }
}

if ($violations.Count -gt 0) {
    Write-Host "src-tauri 下出现了 utils/common/helpers 命名的文件或目录："
    $violations | Sort-Object | ForEach-Object { Write-Host "  $_" }
    throw "Static guard failed (R4)：禁止新建 utils/common/helpers。按归属放到对应功能域下，并用能说明用途的名字命名。"
}

Write-Host "[ok] src-tauri 下没有 utils/common/helpers 命名（扫描 $scanned 项）"
