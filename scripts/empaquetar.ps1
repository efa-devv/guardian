# Genera dist\GuardianFamilyAI con Guardian.exe y la guia. No copia .env ni data: cada instalacion crea los suyos.
# Uso:  powershell -ExecutionPolicy Bypass -File scripts\empaquetar.ps1

$ErrorActionPreference = "Stop"
$raiz = Split-Path $PSScriptRoot -Parent
Set-Location $raiz
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"

# El enlazador de MSVC falla con rutas de mas de 260 caracteres; una carpeta de compilacion corta lo evita.
if (-not $env:CARGO_TARGET_DIR -and $raiz.Length -gt 60) {
    $env:CARGO_TARGET_DIR = "$env:USERPROFILE\.guardian-target"
}
$salida = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$raiz\target" }

cargo build --release -p guardian-app
if ($LASTEXITCODE -ne 0) { throw "La compilacion fallo" }

$destino = "$raiz\dist\GuardianFamilyAI"
New-Item -ItemType Directory -Force $destino | Out-Null
Copy-Item "$salida\release\Guardian.exe" $destino -Force
Copy-Item "$raiz\docs\guia-de-uso.md" "$destino\LEEME.md" -Force

$exe = Get-Item "$destino\Guardian.exe"
Write-Host "Listo: $($exe.FullName) ($([math]::Round($exe.Length / 1MB, 1)) MB)" -ForegroundColor Green
