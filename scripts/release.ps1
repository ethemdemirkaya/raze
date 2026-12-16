# Builds the release artifacts into target\dist for each Windows architecture: NSIS installer, MSI
# (where WiX supports the architecture), a portable zip, and SHA256 checksums.
#   .\scripts\release.ps1                         # x64 only
#   .\scripts\release.ps1 -Targets x64,arm64,x86  # every architecture
# Local paths (Cargo and rustup homes, the checkout) are remapped so they do not end up in the binaries.
param([string[]]$Targets = @("x64"))
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE ".rustup" }
$env:RUSTFLAGS = "--remap-path-prefix=$cargoHome=/cargo --remap-path-prefix=$rustupHome=/rustup --remap-path-prefix=$root=/raze"
# A separate target folder: different RUSTFLAGS must not mix with everyday build artifacts.
$target = "$root\target\release-build"
$env:CARGO_TARGET_DIR = $target
function Check($what) { if ($LASTEXITCODE -ne 0) { throw "$what failed ($LASTEXITCODE)" } }

$triples = @{ x64 = "x86_64-pc-windows-msvc"; arm64 = "aarch64-pc-windows-msvc"; x86 = "i686-pc-windows-msvc" }
$version = (Select-String -Path "$root\Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
$dist = "$root\target\dist"
Remove-Item $dist -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $dist | Out-Null

Push-Location "$root\apps\raze-ui"
try { npm ci; Check "npm ci" } finally { Pop-Location }

foreach ($arch in $Targets) {
    $triple = $triples[$arch]
    if (-not $triple) { throw "unknown architecture $arch (use x64, arm64 or x86)" }
    rustup target add $triple; Check "rustup target add"
    Push-Location "$root\apps\raze-ui"
    try { npx tauri build --target $triple; Check "tauri build $arch" } finally { Pop-Location }
    cargo build --release -p raze-cli --target $triple --manifest-path "$root\Cargo.toml"; Check "cargo build $arch"

    $out = "$target\$triple\release"
    $portable = "$dist\raze-$arch"
    New-Item -ItemType Directory -Force $portable | Out-Null
    Copy-Item "$out\raze-ui.exe", "$out\raze.exe", "$root\LICENSE" $portable
    New-Item -ItemType File "$portable\raze.portable" | Out-Null
    Compress-Archive -Path "$portable\*" -DestinationPath "$dist\raze-$version-portable-$arch.zip"
    Remove-Item $portable -Recurse
    Get-ChildItem "$out\bundle\nsis\*.exe", "$out\bundle\msi\*.msi" -ErrorAction SilentlyContinue | Copy-Item -Destination $dist
}

Get-ChildItem $dist -File | Where-Object Name -ne "SHA256SUMS.txt" | ForEach-Object {
    "{0}  {1}" -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower(), $_.Name
} | Set-Content "$dist\SHA256SUMS.txt"
Get-ChildItem $dist
