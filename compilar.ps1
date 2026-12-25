# Compila Bruma. Usa el Rust guardado en .herramientas si existe; si no, el instalado en el PC.
$cargo = 'cargo'
if (Test-Path "$PSScriptRoot\.herramientas\cargo\bin\cargo.exe") {
    $env:CARGO_HOME  = "$PSScriptRoot\.herramientas\cargo"
    $env:RUSTUP_HOME = "$PSScriptRoot\.herramientas\rustup"
    $cargo = "$env:CARGO_HOME\bin\cargo.exe"
}
& $cargo build --release --manifest-path "$PSScriptRoot\Cargo.toml"
if ($LASTEXITCODE -eq 0) { Copy-Item "$PSScriptRoot\target\release\bruma.exe" "$PSScriptRoot\Bruma.exe" -Force }
