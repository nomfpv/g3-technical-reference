param([Parameter(Mandatory=$true)][string]$Upstream, [switch]$DebugBuild)
$ErrorActionPreference = 'Stop'
$workspace = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$source = (Resolve-Path -LiteralPath $Upstream).Path
$destination = [IO.Path]::GetFullPath((Join-Path $workspace 'target\toolya-offline-src'))
if (-not $destination.StartsWith($workspace + [IO.Path]::DirectorySeparatorChar, [StringComparison]::OrdinalIgnoreCase)) { throw 'Build destination escaped workspace' }
foreach ($required in @('core\Cargo.toml','core\src\lib.rs','cli\src\usb.rs','NOTICE','LICENSE')) {
    if (-not (Test-Path -LiteralPath (Join-Path $source $required))) { throw "Missing upstream file: $required" }
}
New-Item -ItemType Directory -Force -Path (Join-Path $destination 'core'), (Join-Path $destination 'app\src') | Out-Null
Copy-Item -LiteralPath (Join-Path $source 'core\Cargo.toml') -Destination (Join-Path $destination 'core\Cargo.toml') -Force
Copy-Item -LiteralPath (Join-Path $source 'core\src') -Destination (Join-Path $destination 'core') -Recurse -Force
Copy-Item -LiteralPath (Join-Path $source 'cli\src\usb.rs') -Destination (Join-Path $destination 'app\src\usb.rs') -Force
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'main.rs'), (Join-Path $PSScriptRoot 'device.rs') -Destination (Join-Path $destination 'app\src') -Force
foreach ($notice in @('NOTICE','LICENSE','THIRD-PARTY-NOTICES')) {
    if (Test-Path -LiteralPath (Join-Path $source $notice)) { Copy-Item -LiteralPath (Join-Path $source $notice) -Destination (Join-Path $destination $notice) -Force }
}
$utf8 = [Text.UTF8Encoding]::new($false)
[IO.File]::WriteAllText((Join-Path $destination 'Cargo.toml'), @'
[workspace]
resolver = "2"
members = ["core", "app"]
[workspace.package]
license = "AGPL-3.0-or-later"
repository = "https://github.com/grom-labs/toolya"
authors = ["grom-labs"]
[profile.release]
strip = true
lto = "thin"
'@, $utf8)
[IO.File]::WriteAllText((Join-Path $destination 'app\Cargo.toml'), @'
[package]
name = "toolya"
version = "0.0.1"
edition = "2024"
license = "AGPL-3.0-or-later"
[dependencies]
toolya-core = { path = "../core" }
gogglesctl-backend = { path = "../../.." }
nusb = "0.1"
pollster = "0.3"
adb_client = { version = "3.2", default-features = false, features = ["usb"] }
serde_json = "1"
image = { version = "0.25", default-features = false, features = ["png"] }
'@, $utf8)
$buildArgs = @('build','--manifest-path',(Join-Path $destination 'Cargo.toml'),'--target-dir',(Join-Path $workspace 'target\toolya-build'),'-p','toolya')
$profile = 'debug'
if (-not $DebugBuild) { $buildArgs += '--release'; $profile = 'release' }
& cargo @buildArgs
if ($LASTEXITCODE -ne 0) { throw 'toolya build failed' }
$publish = Join-Path $workspace "target\$profile"
New-Item -ItemType Directory -Force -Path $publish | Out-Null
Copy-Item -LiteralPath (Join-Path $workspace "target\toolya-build\$profile\toolya.exe") -Destination (Join-Path $publish 'toolya.exe') -Force
Copy-Item -LiteralPath (Join-Path $destination 'NOTICE') -Destination (Join-Path $publish 'toolya-NOTICE') -Force
Write-Output "Built $(Join-Path $publish 'toolya.exe')"
