$root = Split-Path -Parent $PSScriptRoot
if (Test-Path -LiteralPath "$root\.tools\cargo\bin\cargo.exe") {
    $env:CARGO_HOME = "$root\.tools\cargo"
    $env:RUSTUP_HOME = "$root\.tools\rustup"
    $env:PATH = "$env:CARGO_HOME\bin;$env:PATH"
}
