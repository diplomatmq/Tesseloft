# Compatibility entry point. Both modules now share the application executable.
param([switch]$PackageOnly)
$before=$env:VEYRA_PACK_ONLY
try {
 if ($PackageOnly) { $env:VEYRA_PACK_ONLY='1' }
 & (Join-Path $PSScriptRoot 'local.ps1')
} finally { $env:VEYRA_PACK_ONLY=$before }
