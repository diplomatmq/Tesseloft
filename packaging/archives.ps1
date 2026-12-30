$ErrorActionPreference='Stop'
Set-Location (Join-Path $PSScriptRoot '..')
$stage = Join-Path $PWD ('target/release-kit-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path "$stage/catalog" -Force | Out-Null
foreach ($sub in @('','update-fixture')) {
    $dir=Join-Path dist/Tesseloft/catalog $sub
    $to=Join-Path "$stage/catalog" $sub
    if ($sub) { New-Item -ItemType Directory -Path $to -Force | Out-Null }
    $list=(Get-Content -Raw -LiteralPath "$dir/modules.json" | ConvertFrom-Json).plugins
    Copy-Item -LiteralPath "$dir/modules.json","$dir/modules.json.sig" -Destination $to
    foreach ($p in $list) {
        $file=Join-Path $dir $p.url
        if ((Get-FileHash -LiteralPath $file).Hash -ne $p.sha256) {throw 'Bad package hash'}
        Copy-Item -LiteralPath $file -Destination $to
    }
    if (!$sub) {
        Compress-Archive -LiteralPath dist/Tesseloft/Tesseloft.exe,"$stage/catalog" -DestinationPath dist/Tesseloft-offline-0.7.0-x64.zip -Force
    }
}
Compress-Archive -LiteralPath dist/Tesseloft/Tesseloft.exe -DestinationPath dist/Tesseloft-offline-0.7.0-x64-portable.zip -Force
Compress-Archive -LiteralPath "$stage/catalog" -DestinationPath dist/Tesseloft-local-store.zip -Force
Get-FileHash -Algorithm SHA256 -LiteralPath dist/Tesseloft/Tesseloft.exe,dist/Tesseloft-offline-0.7.0-x64-portable.zip,dist/Tesseloft-local-store.zip,dist/Tesseloft/catalog/cursortails-0.6.2-x64.vypkg,dist/Tesseloft/catalog/glowdock-0.6.2-x64.vypkg,dist/Tesseloft-offline-0.7.0-x64.zip | ForEach-Object { "$($_.Hash.ToLowerInvariant())  $([System.IO.Path]::GetFileName($_.Path))" } | Set-Content -Encoding ASCII -LiteralPath dist/Tesseloft/SHA256SUMS.txt
