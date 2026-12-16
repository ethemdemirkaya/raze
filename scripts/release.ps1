# Builds the release artifacts into target\dist: NSIS installer, MSI, portable zip and checksums.
# Local paths (Cargo and rustup homes, the checkout) are remapped so they do not end up in the binaries.
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
$rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $env:USERPROFILE ".rustup" }
$env:RUSTFLAGS = "--remap-path-prefix=$cargoHome=/cargo --remap-path-prefix=$rustupHome=/rustup --remap-path-prefix=$root=/raze"
# A separate target folder: different RUSTFLAGS must not mix with everyday build artifacts.
$target = "$root\target\release-build"
$env:CARGO_TARGET_DIR = $target
function Check($what) { if ($LASTEXITCODE -ne 0) { throw "$what failed ($LASTEXITCODE)" } }

$version = (Select-String -Path "$root\Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
Push-Location "$root\apps\raze-ui"
try {
    npm ci; Check "npm ci"
    npx tauri build; Check "tauri build"
} finally { Pop-Location }
cargo build --release -p raze-cli --manifest-path "$root\Cargo.toml"; Check "cargo build"

$dist = "$root\target\dist"
Remove-Item $dist -Recurse -Force -ErrorAction SilentlyContinue
$portable = "$dist\raze"
New-Item -ItemType Directory -Force $portable | Out-Null
Copy-Item "$target\release\raze-ui.exe", "$target\release\raze.exe", "$root\LICENSE" $portable
New-Item -ItemType File "$portable\raze.portable" | Out-Null
Compress-Archive -Path "$portable\*" -DestinationPath "$dist\raze-$version-portable-x64.zip"
Remove-Item $portable -Recurse
Copy-Item "$target\release\bundle\nsis\*.exe", "$target\release\bundle\msi\*.msi" $dist
Get-ChildItem $dist -File | ForEach-Object {
    "{0}  {1}" -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower(), $_.Name
} | Set-Content "$dist\SHA256SUMS.txt"
Get-ChildItem $dist
