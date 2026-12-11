# Compila el ejecutable que se publica (KPS-Counter.exe) sin rutas locales incrustadas.
#
# Rust guarda en el binario la ruta del código fuente de algunos mensajes internos de las
# dependencias (por ejemplo `C:\Users\<usuario>\.cargo\registry\src\...`). Este script compila
# con `--remap-path-prefix`, que sustituye la carpeta del usuario, la de Cargo y la del proyecto
# por nombres genéricos, y después comprueba que el .exe no contiene ninguna de ellas.
#
# Uso:  powershell -ExecutionPolicy Bypass -File scripts\build-release.ps1
# El resultado queda en target\x86_64-pc-windows-msvc\release\KPS-Counter.exe.
$ErrorActionPreference = 'Stop'
$target = 'x86_64-pc-windows-msvc'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }

# Si varias sustituciones coinciden, gana la última: de la más general a la más concreta.
$remaps = @(
    @($env:USERPROFILE, '~'),
    @($cargoHome, '~/.cargo'),
    @($root, '.')
)
$flags = @("'-C'", "'target-feature=+crt-static'") +
    ($remaps | ForEach-Object { "'--remap-path-prefix=$($_[0])=$($_[1])'" })
$config = "target.$target.rustflags=[$($flags -join ', ')]"

Push-Location $root
try {
    $ErrorActionPreference = 'Continue'
    cargo build --release --target $target --config $config
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
    $ErrorActionPreference = 'Stop'
} finally {
    Pop-Location
}

$exe = Join-Path $root "target\$target\release\KPS-Counter.exe"
$bytes = [IO.File]::ReadAllBytes($exe)
$ascii = [Text.Encoding]::GetEncoding(28591).GetString($bytes)
$utf16 = [Text.Encoding]::Unicode.GetString($bytes)
$utf16odd = [Text.Encoding]::Unicode.GetString($bytes, 1, $bytes.Length - 1)
foreach ($path in @($env:USERPROFILE, $cargoHome, $root)) {
    foreach ($text in @($ascii, $utf16, $utf16odd)) {
        if ($text.IndexOf($path, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
            throw "$exe still contains a local path"
        }
    }
}
if ($ascii.IndexOf('VCRUNTIME140.dll', [StringComparison]::OrdinalIgnoreCase) -ge 0) {
    throw "$exe depends on the Visual C++ runtime (crt-static was not applied)"
}
$hash = (Get-FileHash $exe -Algorithm SHA256).Hash
"OK: $exe"
"    $($bytes.Length) bytes, no local paths, static CRT"
"    SHA-256 $hash"
