# 守卫：lib.rs 的每个 pub mod 都必须有对应的落地文件。
#
# 目的：external-agent 是多人共用一棵工作树的 crate，模块登记行（pub mod xxx;）一旦
# 先提交、文件后落地，HEAD 就编不过——任何人新拉这份提交跑 cargo check 都会失败，
# 而且失败原因和他们自己的改动毫无关系。这个形状已经发生过两次。
#
# 判定：src-tauri/crates/external-agent/src/lib.rs 里每一条顶层 `pub mod NAME;`
# 都必须在同一目录下存在 NAME.rs 或 NAME/mod.rs。只看顶层：`mod` 写在别处的
# 子模块不在本守卫范围（那里由编译器自己报错，而且不会让 HEAD 整棵塌）。

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Set-Location $repoRoot

$crateSrc = "src-tauri/crates/external-agent/src"
$libPath = "$crateSrc/lib.rs"

if (-not (Test-Path $libPath)) {
    Write-Host "[skip] 找不到 $libPath —— 该 crate 尚未并入本分支，跳过"
    exit 0
}

$violations = @()
$checked = 0

foreach ($line in Get-Content $libPath -Encoding utf8) {
    $trimmed = $line.Trim()
    if (-not $trimmed.StartsWith("pub mod ")) { continue }

    $m = [regex]::Match($trimmed, '^pub mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;')
    if (-not $m.Success) { continue }

    $name = $m.Groups[1].Value
    $checked++

    $flat = Join-Path $crateSrc "${name}.rs"
    $nested = Join-Path $crateSrc "${name}\mod.rs"

    if (-not (Test-Path $flat) -and -not (Test-Path $nested)) {
        $violations += "lib.rs : pub mod ${name}; 没有落地文件（既无 ${name}.rs 也无 ${name}/mod.rs）"
    }
}

if ($violations.Count -gt 0) {
    Write-Host "lib.rs 里登记了不存在的模块："
    $violations | Sort-Object | ForEach-Object { Write-Host "  $_" }
    throw "Static guard failed：登记行必须和落地文件在同一次提交里。模块没写完就不要加登记行——未登记的文件不参与编译，写一半不影响别人；一登记，半成品就成了整个 crate 的编译门。"
}

Write-Host "[ok] lib.rs 的 $checked 条 pub mod 全部有落地文件"
