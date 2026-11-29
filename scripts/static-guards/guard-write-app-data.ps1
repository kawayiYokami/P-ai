# 禁止新增 write_app_data() 调用点。
#
# 允许的调用形态按「参数表达式」判定，不按整行文本：空格、换行、行尾分号、
# 是否被 cargo fmt 折行，都不参与比对。此前用整行 `-eq` 精确匹配，fmt 一折行
# 正常代码就变成违规，守卫会在没人改行为的情况下假红。

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Set-Location $repoRoot

$allowedArgs = @(
    'path,&parsed',
    '&state.data_path,data',
    '&state.data_path,&pending.data',
    '&data_path,&data_to_write'
)

$files = Get-ChildItem -Path "src-tauri/src/features" -Recurse -Filter *.rs
$violations = @()

foreach ($file in $files) {
    $text = Get-Content $file.FullName -Raw
    if ([string]::IsNullOrWhiteSpace($text)) { continue }

    $relative = Resolve-Path -Relative $file.FullName

    foreach ($match in [regex]::Matches($text, 'write_app_data\s*\(')) {
        $start = $match.Index

        # 函数定义本身不算调用点：紧邻前缀是 `fn `
        $prefixStart = [Math]::Max(0, $start - 8)
        $prefix = $text.Substring($prefixStart, $start - $prefixStart)
        if ($prefix -match 'fn\s*$') { continue }

        # 从开括号起做括号配平，取出完整参数串；限 400 字符防止异常输入拖死扫描
        $openIndex = $start + $match.Length - 1
        $depth = 0
        $end = -1
        $limit = [Math]::Min($text.Length - 1, $openIndex + 400)
        for ($i = $openIndex; $i -le $limit; $i++) {
            $ch = $text[$i]
            if ($ch -eq '(') {
                $depth++
            } elseif ($ch -eq ')') {
                $depth--
                if ($depth -eq 0) { $end = $i; break }
            }
        }

        $lineNo = ($text.Substring(0, $start) -split "`n").Count

        if ($end -lt 0) {
            $violations += "$relative`:$lineNo : 无法解析 write_app_data 的参数边界（超过 400 字符）"
            continue
        }

        $argText = $text.Substring($openIndex + 1, $end - $openIndex - 1)
        # 去掉全部空白，再去掉 rustfmt 折行时留下的尾随逗号
        $normalized = ($argText -replace '\s+', '').TrimEnd(',')

        if ($allowedArgs -notcontains $normalized) {
            $violations += "$relative`:$lineNo : write_app_data($normalized)"
        }
    }
}

if ($violations.Count -gt 0) {
    Write-Host "发现未批准的 write_app_data() 调用点："
    $violations | Sort-Object | ForEach-Object { Write-Host "  $_" }
    throw "Static guard failed: 禁止新增 write_app_data() 调用点，请改用分片写入 API。"
}

Write-Host "[ok] write_app_data() 调用点静态守卫通过（$($files.Count) 个文件）"
