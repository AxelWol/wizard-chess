# Builds the browser version into .\dist
#   .\build-web.ps1                 both renderers
#   .\build-web.ps1 -Only webgpu    just one
param([ValidateSet('webgpu', 'webgl')][string[]]$Only = @('webgpu', 'webgl'))
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
if ($env:USERPROFILE) { $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH" }

$want = (Select-String -Path Cargo.lock -Pattern 'name = "wasm-bindgen"' -Context 0, 1).Context.PostContext[0] -replace '.*"(.+)"', '$1'
$have = if (Get-Command wasm-bindgen -ErrorAction Ignore) { (wasm-bindgen --version) -replace '.* ', '' }
if ($have -ne $want) {
    cargo install wasm-bindgen-cli --version $want --locked --force
    if ($LASTEXITCODE) { throw 'wasm-bindgen could not be installed' }
}

New-Item -ItemType Directory -Force dist | Out-Null
foreach ($kind in $Only) {
    # The two renderers need different engine features, so each keeps its own cache.
    cargo build -p wizard-chess --profile web --target wasm32-unknown-unknown --features $kind --target-dir "target/$kind"
    if ($LASTEXITCODE) { throw "$kind build failed" }
    wasm-bindgen --target web --no-typescript --remove-name-section --out-dir "dist/$kind" "target/$kind/wasm32-unknown-unknown/web/wizard-chess.wasm"
    if ($LASTEXITCODE) { throw "$kind packaging failed" }
    ./licences.ps1 -Target wasm32-unknown-unknown -Features $kind -Out "dist/$kind/THIRD-PARTY.txt"
}
Copy-Item web/index.html, LICENSE.md dist -Force
Copy-Item crates/game/assets/fonts/OFL.txt dist/FONT-LICENCE.txt -Force
Write-Host 'Built dist. Run .\serve-web.ps1 and open http://localhost:8080'
