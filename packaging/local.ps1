$ErrorActionPreference='Stop'
Set-Location (Join-Path $PSScriptRoot '..')
. ./packaging/env.ps1
if (!(Test-Path packaging/test-public.hex)) { Copy-Item catalog/test-public.hex packaging/test-public.hex }
& cargo build --release --locked -p veyra-pack
if ($LASTEXITCODE) {throw 'Build failed'}
& target/release/veyra-pack.exe modules dist/Tesseloft/catalog
if ($LASTEXITCODE) {throw 'Signing failed'}
Copy-Item -LiteralPath dist/Tesseloft/catalog/modules.json,dist/Tesseloft/catalog/modules.json.sig -Destination catalog
if ($env:VEYRA_PACK_ONLY) {return}
& cargo build --release --locked -p veyra --features test-store
if ($LASTEXITCODE) {throw 'Core failed'}
Copy-Item -LiteralPath target/release/veyra.exe -Destination dist/Tesseloft/Tesseloft.exe
& ./packaging/archives.ps1
