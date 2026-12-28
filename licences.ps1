# Writes the licence texts of every library that ends up in a build.
#   .\licences.ps1 -Target x86_64-pc-windows-msvc -Out THIRD-PARTY.txt
param([Parameter(Mandatory)][string]$Target, [Parameter(Mandatory)][string]$Out, [string]$Features = '')
$ErrorActionPreference = 'Stop'

$more = if ($Features) { @('--features', "wizard-chess/$Features") } else { @() }
$meta = cargo metadata --format-version 1 --locked --filter-platform $Target @more | ConvertFrom-Json
if ($LASTEXITCODE) { throw 'cargo metadata failed' }
$used = @{}
foreach ($n in $meta.resolve.nodes) { $used[$n.id] = $true }

$texts = [ordered]@{}
$list = foreach ($p in $meta.packages | Where-Object { $_.source -and $used[$_.id] } | Sort-Object name, version) {
    $name = "$($p.name) $($p.version)"
    $files = Get-ChildItem (Split-Path $p.manifest_path) -File |
        Where-Object { $_.Name -match '^(licen[cs]e|copying|notice|unlicense|copyright)' }
    foreach ($f in $files) {
        $text = [IO.File]::ReadAllText($f.FullName).Replace("`r`n", "`n").Trim()
        if (-not $text) { continue }
        if (-not $texts.Contains($text)) { $texts[$text] = [Collections.Generic.List[string]]::new() }
        if (-not $texts[$text].Contains($name)) { $texts[$text].Add($name) }
    }
    "$name  ($($p.license))  $($p.repository)"
}
if (-not $list) { throw 'no libraries found' }

$rule = '=' * 80
$parts = @("Stonewake includes the following open source libraries.", ($list -join "`n"))
foreach ($t in $texts.Keys) { $parts += "$rule`n$($texts[$t] -join ', ')`n$rule`n`n$t" }
[IO.File]::WriteAllText([IO.Path]::Combine($PWD.Path, $Out), ($parts -join "`n`n") + "`n")
Write-Host "$Out lists $(@($list).Count) libraries"
