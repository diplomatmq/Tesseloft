param([switch]$Sign)
$ErrorActionPreference='Stop'
Set-Location (Join-Path $PSScriptRoot '..')
. ./packaging/env.ps1
if (!(Test-Path packaging/test-public.hex)) { Copy-Item catalog/test-public.hex packaging/test-public.hex }
$version = (cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json).packages.Where({$_.name -eq 'veyra'})[0].version
if (!$version) {throw 'Missing core version'}
cargo build --release --locked -p veyra-pack -p veyra --features veyra/updates
if ($LASTEXITCODE) {throw 'Build failed'}
$stage = "target/bundle-$([guid]::NewGuid().ToString('N'))"
New-Item -ItemType Directory -Path "$stage/catalog" -Force | Out-Null
Copy-Item target/release/veyra.exe "$stage/Tesseloft.exe"
if ($Sign) {
    $keyPath = Join-Path $env:LOCALAPPDATA 'Tesseloft-Signing/release.dpapi'
    $key = Get-Content -Raw $keyPath | ForEach-Object { ConvertTo-SecureString $_.Trim() }
    try {
        [System.Net.NetworkCredential]::new('', $key).Password | & target/release/veyra-pack.exe release $stage $version
        if ($LASTEXITCODE) {throw 'Signing failed'}
    } finally { $key.Dispose() }
    $signatures = [ordered]@{'modules.json'=(Get-Content -Raw "$stage/catalog/modules.json.sig")}
    foreach ($entry in (Get-Content -Raw "$stage/catalog/modules.json" | ConvertFrom-Json).plugins) {
        $signatures[$entry.url]=$entry.signature
    }
    $signatures | ConvertTo-Json | Set-Content -Encoding utf8NoBOM packaging/bundle-signatures.json
} else {
    & target/release/veyra-pack.exe bundle "$stage/catalog"
    if ($LASTEXITCODE) {throw 'Offline bundle differs from signed release'}
}
New-Item -ItemType Directory -Path dist -Force | Out-Null
Compress-Archive -LiteralPath "$stage/Tesseloft.exe","$stage/catalog" -DestinationPath "dist/Tesseloft-$version-x64.zip" -Force
if ($Sign) {
    $out="dist/updates/$version"
    New-Item -ItemType Directory -Force -Path "$out/stable","$out/plugins" | Out-Null
    Copy-Item -LiteralPath "$stage/Tesseloft.exe","$stage/core.json","$stage/core.json.sig" -Destination "$out/stable"
    Copy-Item "$stage/catalog/*" -Destination "$out/plugins"
    Write-Host "Signed assets in $out"
}
Write-Host "Tesseloft $version files in $stage"
