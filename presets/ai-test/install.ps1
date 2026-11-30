# Installs the AI test set (86 tick strategies "ai-…" + 87 filters; the same as Strategies → «Набор ИИ» in the app) into %APPDATA%\Tickvane.
# Close Tickvane first: the app keeps the filter list in memory and would overwrite the file on its next save.
$ErrorActionPreference = 'Stop'
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$root = Join-Path $env:APPDATA 'Tickvane'
$sdir = Join-Path $root 'strategies'
$ffile = Join-Path $root 'scan-filters.json'
$stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
$utf8 = New-Object System.Text.UTF8Encoding $false

Read-Host 'Close Tickvane, then press Enter' | Out-Null
New-Item -ItemType Directory -Force -Path $sdir | Out-Null

# strategies: back up any file with the same id, then copy
$n = 0
Get-ChildItem (Join-Path $here 'strategies') -Filter 'ai-*.json' | ForEach-Object {
    $dst = Join-Path $sdir $_.Name
    if (Test-Path $dst) { Copy-Item $dst "$dst.bak-$stamp" }
    Copy-Item $_.FullName $dst -Force
    $n++
}
Write-Host "Strategies copied: $n"

# filters: keep the owner's filters, replace ours by id
$ours = @(); foreach ($x in (Get-Content -Raw -Encoding UTF8 (Join-Path $here 'ai-filters.json') | ConvertFrom-Json)) { $ours += $x }
$ids = $ours | ForEach-Object { $_.id }
$old = @()
if (Test-Path $ffile) {
    Copy-Item $ffile "$ffile.bak-$stamp"
    $txt = Get-Content -Raw -Encoding UTF8 $ffile
    if ($txt -and $txt.Trim()) { foreach ($x in ($txt | ConvertFrom-Json)) { $old += $x } }
}
$keep = @($old | Where-Object { $ids -notcontains $_.id })
$all = @($keep) + @($ours)
$json = ConvertTo-Json -InputObject $all -Depth 8 -Compress
[System.IO.File]::WriteAllText($ffile, $json, $utf8)
Write-Host "Filters: kept yours $($keep.Count), added $($ours.Count). Backups: *.bak-$stamp"
Read-Host 'Done. Start Tickvane. Press Enter to close' | Out-Null
