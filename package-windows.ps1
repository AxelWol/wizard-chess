# Builds the Windows download: .\release\stonewake-<version>-windows-x64.zip
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
# Build the C++ runtime in, so the game starts on a PC that does not have it installed.
$env:RUSTFLAGS = '-C target-feature=+crt-static'
$env:CARGO_TARGET_DIR = Join-Path $PSScriptRoot 'target\windows'

$version = (Select-String Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
cargo build -p wizard-chess --release --locked
if ($LASTEXITCODE) { throw 'build failed' }

$name = "stonewake-$version-windows-x64"
$dir = "release\$name"
if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
New-Item -ItemType Directory -Force $dir | Out-Null
Copy-Item "$env:CARGO_TARGET_DIR\release\wizard-chess.exe" "$dir\Stonewake.exe"
Copy-Item MANUAL.md, LICENSE.md $dir
Copy-Item crates\game\assets\fonts\OFL.txt "$dir\FONT-LICENCE.txt"
.\licences.ps1 -Target x86_64-pc-windows-msvc -Out "$dir\THIRD-PARTY.txt"

$zip = "release\$name.zip"
Compress-Archive $dir $zip -Force
$hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
[IO.File]::WriteAllText("$PSScriptRoot\$zip.sha256", "$hash  $name.zip`n")
Write-Host "Built $zip"
