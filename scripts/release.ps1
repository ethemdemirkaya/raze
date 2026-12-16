# Builds the release artifacts into target\dist: NSIS installer, MSI, portable zip and checksums.
# Local paths (the Cargo home, the checkout) are remapped so they do not end up in the binaries.
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
$env:RUSTFLAGS = "--remap-path-prefix=$cargoHome=/cargo --remap-path-prefix=$root=/raze"

$version = (Select-String -Path "$root\Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
Push-Location "$root\apps\raze-ui"
try {
    npm ci
    npx tauri build
} finally { Pop-Location }
cargo build --release -p raze-cli --manifest-path "$root\Cargo.toml"

$dist = "$root\target\dist"
Remove-Item $dist -Recurse -Force -ErrorAction SilentlyContinue
$portable = "$dist\raze"
New-Item -ItemType Directory -Force $portable | Out-Null
Copy-Item "$root\target\release\raze-ui.exe", "$root\target\release\raze.exe", "$root\LICENSE" $portable
New-Item -ItemType File "$portable\raze.portable" | Out-Null
Compress-Archive -Path "$portable\*" -DestinationPath "$dist\raze-$version-portable-x64.zip"
Remove-Item $portable -Recurse
Copy-Item "$root\target\release\bundle\nsis\*.exe", "$root\target\release\bundle\msi\*.msi" $dist
Get-ChildItem $dist -File | ForEach-Object {
    "{0}  {1}" -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower(), $_.Name
} | Set-Content "$dist\SHA256SUMS.txt"
Get-ChildItem $dist
