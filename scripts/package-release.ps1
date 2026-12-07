#Requires -Version 5.1
<#
.SYNOPSIS
    Builds and assembles the g3workbench Windows folder.

.DESCRIPTION
    Copies what a build already produced into one folder, stamps it, and prints the
    payload table. It builds the three crates and SDK example unless -SkipBuild is given, then
    copies - never moves - every payload file, so the crates keep their target trees.

    Layout written under <OutDir>:

        g3workbench\
            g3workbench.exe                goggles-ui\target\<cfg>\goggles-ui.exe
            START HERE.txt             first run, recovery and removal instructions
            README.md                  goggles-ui\README.md            (if present)
            LICENSE                    repository LICENSE   (if present, else -RequireLicense refuses)
            LICENSES\                  repository + goggles-ui LICENSES\ trees (if present)
            tools\
                preflight.ps1          scripts\preflight.ps1
                preflight-flight.ps1   flight-log evidence parser used by preflight.ps1
                restore.sh             integrations\toolya\restore.sh   (required)
            goggles_ui.pdb             goggles-ui\target\debug\...     (Debug only)
            version.json               written by this script
            runtime\
                g3workbench-backend.exe    goggles-backend\target\<cfg>\gogglesctl-backend.exe
                g3workbench-device.exe     configured-device ADB companion
                toolya-NOTICE          upstream attribution for the reused backend-v1 code
                README.md              goggles-backend\README.md       (if present)
                toolya-LICENSE         upstream licence for the reused backend-v1 code
                gogglesctl_backend.pdb goggles-backend\target\debug\... (Debug only)
                LICENSES\              goggles-backend\LICENSES\       (if present)
                natartos-dist\         references\natartos-offline\*

    Licence policy: this repository has no LICENSE of its own, so a root LICENSE is
    optional and its absence is reported as skipped, never invented. -RequireLicense turns
    that absence into a refusal before anything is built, for a release that must carry its
    own terms. Either way, any LICENSES\ directory that does exist is collected, so the
    third-party text the payload links against travels with it.

    Tools: tools\ carries the scripts someone needs when the app will not start -
    scripts\preflight.ps1, the read-only device gate, and restore.sh, the on-device tree
    restore that is pulled from /data/local/tmp at backup time. restore.sh is looked for in
    integrations\toolya\restore.sh (where it lives), then the backend root, then the natartos
    payload directory; the copy that ships must be the copy the backend embeds with
    include_str! in src\backup.rs and stages to the headset, so a restore.sh newer than the
    backend executable is called out as stale below. The package requires both preflight
    scripts and restore.sh so setup and recovery work from a relocated folder.

            plugin-sdk\
                hello_world.so         goggles-backend\target\plugin-sdk\hello_world.so
                hello_world.json       checked-in plugin-sdk\hello_world.json

    Configuration: Release is what ships. Debug also packages, but a debug build is not a
    shippable release - goggles-ui\src\main.rs keeps windows_subsystem = "windows" for
    non-debug builds only, so the launcher is a console program, and
    goggles-ui\src\app.rs turns dev_tools on under debug_assertions. The script says both
    out loud and copies the two .pdb files, because debug binaries without symbols are not
    worth shipping. The switch is -Configuration Debug.

    Freshness: the script compares each binary with the newest input that produces it.
    A stale input stops publication unless -AllowStale is supplied.

    goggles-ui/src/backend/transport.rs resolves the backend as
    "<own folder>\runtime\g3workbench-backend.exe", and goggles-backend\src\dispatch.rs
    defaults platform_dir to "<own folder>\natartos-dist", so the two nesting levels are
    load-bearing, not cosmetic.

    The whole thing is assembled in a staging folder inside <OutDir> and renamed into
    place only after every file is copied and hashed. A failure before that point leaves
    any previous release folder untouched and leaves no partial folder behind.

.PARAMETER Version
    Optional release-version assertion. Must match the UI Cargo manifest.

.PARAMETER Configuration
    Cargo profile to package. Release (default) builds with --release and reads
    target\release; Debug builds without --release and reads target\debug, copies the two
    .pdb files, and prints the console-window and dev-tools caveats that come with a
    debug_assertions build.

.PARAMETER OutDir
    Parent folder for the release. Relative paths resolve against the repository root.
    Default: dist

.PARAMETER SkipBuild
    Package the binaries already in the target trees and skip the builds.

.PARAMETER AllowStale
    Package stale binaries anyway. Staleness is a refusal by default; this switch prints the
    same "stale:" report as a warning, packages the payload, and exits 0. For a dry run over
    a tree that is about to be rebuilt - never for a release someone will install, because a
    payload binary older than its own source is a binary that does not contain the source.

.PARAMETER RequireLicense
    Refuse to package when the repository has no root LICENSE, or when a script that
    belongs in tools\ is missing. Off by default: this project is not open source, so
    packaging reports the missing LICENSE as skipped and ships the third-party licence
    material it does have. Pass this for a release that must carry its own terms and its
    full tool set.

.EXAMPLE
    powershell -NoProfile -File scripts\package-release.ps1 -Version 0.1.0

.EXAMPLE
    powershell -NoProfile -File scripts\package-release.ps1 -Version 0.1.0 -SkipBuild

.EXAMPLE
    powershell -NoProfile -File scripts\package-release.ps1 -Version 0.1.0 -RequireLicense

.EXAMPLE
    powershell -NoProfile -File scripts\package-release.ps1 -Version 0.1.0 -Configuration Debug

.EXAMPLE
    powershell -NoProfile -File scripts\package-release.ps1 -Version 0.1.0 -SkipBuild -AllowStale
#>
[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [string]$Version,

    [ValidateSet('Release', 'Debug')]
    [string]$Configuration = 'Release',

    [string]$OutDir = 'dist',

    [switch]$SkipBuild,

    [switch]$AllowStale,

    [switch]$RequireLicense
)

$ErrorActionPreference = 'Stop'

$AppName = 'g3workbench'
$UiExeName = 'goggles-ui.exe'
$BackendExeName = 'gogglesctl-backend.exe'
$PublishedBackendName = 'g3workbench-backend.exe'
$CompanionExeName = 'g3workbench-device.exe'
$LoaderName = 'natartos_loader.so'
$PluginSoName = 'hello_world.so'
$PluginJsonName = 'hello_world.json'

# Checked-in runtime configuration that ships beside the natartos payload. These are
# tracked source files under references\natartos-offline, not build output, so they are
# copied explicitly and listed by name instead of riding along with a wildcard.
$CheckedInConfigs = @(
    'manifest.json'
    'hook_bitmap.json'
    'hook_menu.json'
    'hook_overlay.json'
    'hook_popen.json'
    'mod_doom.json'
    'mod_stream.json'
)

$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

function Get-Sha256Hex {
    param([Parameter(Mandatory = $true)][string]$Path)

    $stream = [System.IO.File]::Open($Path, [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read, [System.IO.FileShare]::ReadWrite)
    try {
        $sha = [System.Security.Cryptography.SHA256]::Create()
        try {
            $bytes = $sha.ComputeHash($stream)
        }
        finally {
            $sha.Dispose()
        }
    }
    finally {
        $stream.Dispose()
    }
    return ([System.BitConverter]::ToString($bytes) -replace '-', '').ToLowerInvariant()
}

function Invoke-CargoBuild {
    param(
        [Parameter(Mandatory = $true)][string]$CrateDir,
        [Parameter(Mandatory = $true)][string[]]$CargoArgs
    )

    $cargo = Get-Command -Name 'cargo' -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $cargo) {
        throw 'Refusing to package: cargo is not on PATH, so the build step cannot run. Re-run with -SkipBuild to package existing binaries.'
    }

    Write-Output ('build: cargo {0}' -f ($CargoArgs -join ' '))
    Write-Output ('       in {0}' -f $CrateDir)

    $exit = 1
    Push-Location -LiteralPath $CrateDir
    try {
        # cargo can die before it touches LASTEXITCODE, so pin it first.
        $global:LASTEXITCODE = 0
        & $cargo.Source @CargoArgs
        $exit = $global:LASTEXITCODE
    }
    finally {
        Pop-Location
    }

    if ($exit -ne 0) {
        throw ('Refusing to package: cargo {0} failed with exit code {1} in {2}. Nothing was assembled.' -f ($CargoArgs -join ' '), $exit, $CrateDir)
    }
    Write-Output 'ok'
}

function Write-FileTable {
    param(
        [Parameter(Mandatory = $true)][object[]]$Rows,
        [Parameter(Mandatory = $true)][string]$Title
    )

    $nameWidth = 4
    $byteWidth = 5
    foreach ($row in $Rows) {
        if ($row.Path.Length -gt $nameWidth) { $nameWidth = $row.Path.Length }
        $digits = ([string]$row.Bytes).Length
        if ($digits -gt $byteWidth) { $byteWidth = $digits }
    }

    $total = 0
    foreach ($row in $Rows) { $total += $row.Bytes }

    Write-Output $Title
    Write-Output ('{0}  {1}  {2}' -f 'FILE'.PadRight($nameWidth), 'BYTES'.PadLeft($byteWidth), 'SHA256')
    Write-Output ('{0}  {1}  {2}' -f ('-' * $nameWidth), ('-' * $byteWidth), ('-' * 64))
    foreach ($row in $Rows) {
        Write-Output ('{0}  {1}  {2}' -f $row.Path.PadRight($nameWidth), ([string]$row.Bytes).PadLeft($byteWidth), $row.Sha256)
    }
    Write-Output ('-' * ($nameWidth + $byteWidth + 64 + 4))
    Write-Output ('{0} file(s), {1} bytes total' -f $Rows.Count, $total)
}

# --- version gate ---------------------------------------------------------
# Runs before anything is built or copied, so a bad version costs nothing.
# --- paths ----------------------------------------------------------------
$repoRoot = [System.IO.Path]::GetFullPath((Join-Path -Path $PSScriptRoot -ChildPath '..'))
$researchRoot = Join-Path -Path $repoRoot -ChildPath 'reference'
$backendRoot = Join-Path -Path $researchRoot -ChildPath 'goggles-backend'
$uiRoot = Join-Path -Path $researchRoot -ChildPath 'goggles-ui'
$companionRoot = Join-Path -Path $backendRoot -ChildPath 'integrations\configured-adb'

if (-not (Test-Path -LiteralPath $backendRoot -PathType Container)) {
    throw ('Refusing to package: backend crate not found at {0}' -f $backendRoot)
}
if (-not (Test-Path -LiteralPath $uiRoot -PathType Container)) {
    throw ('Refusing to package: UI crate not found at {0}' -f $uiRoot)
}

$uiManifest = Join-Path -Path $uiRoot -ChildPath 'Cargo.toml'
$cargo = Get-Command -Name 'cargo' -CommandType Application -ErrorAction Stop | Select-Object -First 1
$metadata = & $cargo.Source metadata --offline --locked --no-deps --format-version 1 --manifest-path $uiManifest
if ($LASTEXITCODE -ne 0) { throw 'Could not read the offline UI Cargo metadata.' }
$uiPackage = @((($metadata -join "`n") | ConvertFrom-Json).packages |
    Where-Object { [System.IO.Path]::GetFullPath($_.manifest_path) -eq $uiManifest })
if ($uiPackage.Count -ne 1) { throw "Cargo metadata did not identify one UI package for $uiManifest." }
$releaseVersion = $uiPackage[0].version
if ($PSBoundParameters.ContainsKey('Version') -and $Version -cne $releaseVersion) {
    throw "Requested version '$Version' differs from the UI manifest version '$releaseVersion'."
}

$profileDir = if ($Configuration -eq 'Release') { 'release' } else { 'debug' }
$backendTarget = Join-Path -Path $backendRoot -ChildPath ('target\' + $profileDir)
$uiTarget = Join-Path -Path $uiRoot -ChildPath ('target\' + $profileDir)
$companionTarget = Join-Path -Path $companionRoot -ChildPath ('target\' + $profileDir)
$pluginSdkOutput = Join-Path -Path $backendRoot -ChildPath 'target\plugin-sdk'
$natartosSrc = Join-Path -Path $backendRoot -ChildPath 'references\natartos-offline'
$toolyaSrc = Join-Path -Path $repoRoot -ChildPath 'third-party\toolya'
$toolyaNotices = @('LICENSE', 'NOTICE', 'THIRD-PARTY-NOTICES')
foreach ($notice in $toolyaNotices) {
    if (-not (Test-Path -LiteralPath (Join-Path $toolyaSrc $notice) -PathType Leaf)) {
        throw "Missing upstream attribution file $notice in $toolyaSrc."
    }
}

if ([System.IO.Path]::IsPathRooted($OutDir)) {
    $outRoot = [System.IO.Path]::GetFullPath($OutDir)
}
else {
    $outRoot = [System.IO.Path]::GetFullPath((Join-Path -Path $repoRoot -ChildPath $OutDir))
}
$finalRoot = Join-Path -Path $outRoot -ChildPath $AppName

# --- licence gate ---------------------------------------------------------
# Runs before the build, so a release that demands its own licence terms costs nothing when
# they are absent. This repository ships no LICENSE of its own and this script invents no
# grant, so the default is to carry on and report the gap; -RequireLicense is the caller
# saying the gap is not acceptable this time.
$rootLicense = Join-Path -Path $repoRoot -ChildPath 'LICENSE'
if ($RequireLicense -and -not (Test-Path -LiteralPath $rootLicense -PathType Leaf)) {
    throw ('Refusing to package: -RequireLicense was passed but the repository has no LICENSE at {0}. Add one, or drop the switch to ship the third-party notices alone.' -f $rootLicense)
}

# --- tools payload --------------------------------------------------------
# What someone needs when the app will not start: the read-only device gate and the
# on-device restore that the backend stages in /data/local/tmp at backup time. Both are
# resolved here, before the build, so the same pass that refuses a missing LICENSE refuses
# a missing tool. restore.sh lives in integrations\toolya and is required - see the refusal
# below - because it is the recovery route that does not need the app to start.
$toolCandidates = @(
    [pscustomobject]@{ Dest = 'preflight.ps1'; Paths = @((Join-Path -Path $repoRoot -ChildPath 'scripts\preflight.ps1')) }
    [pscustomobject]@{ Dest = 'preflight-flight.ps1'; Paths = @((Join-Path -Path $repoRoot -ChildPath 'scripts\preflight-flight.ps1')) }
    [pscustomobject]@{ Dest = 'restore.sh'; Paths = @(
        (Join-Path -Path $backendRoot -ChildPath 'integrations\toolya\restore.sh')
        (Join-Path -Path $backendRoot -ChildPath 'restore.sh')
        (Join-Path -Path $natartosSrc -ChildPath 'restore.sh')
    ) }
)
$toolsShipped = @()
$toolsMissing = @()
foreach ($tool in $toolCandidates) {
    $found = $null
    foreach ($candidate in $tool.Paths) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) { $found = $candidate; break }
    }
    if ($found) {
        $toolsShipped += [pscustomobject]@{ Dest = $tool.Dest; Source = $found }
    }
    else {
        $toolsMissing += $tool
    }
}
if ($RequireLicense -and $toolsMissing.Count -gt 0) {
    $detail = ($toolsMissing | ForEach-Object { '  - {0} not found; searched: {1}' -f $_.Dest, ($_.Paths -join '; ') }) -join [Environment]::NewLine
    throw ('Refusing to package: -RequireLicense was passed but {0} tool script(s) are missing from the tree.{1}{2}{1}Ship them, or drop the switch to package the tools that do exist.' -f $toolsMissing.Count, [Environment]::NewLine, $detail)
}

if ($toolsMissing.Count -gt 0) {
    $missingTools = ($toolsMissing | ForEach-Object { $_.Dest }) -join ', '
    throw "Refusing to package without the bundled preflight and recovery tools. Missing $missingTools."
}

# The offline payload is what an install stages and what a manual recovery pushes back. Its
# manifest declares a sha256 for every artefact; if the bytes beside it disagree with those
# digests, the kit is already lying about itself and shipping it bakes the lie into the
# installer's hands (docs/BRICK-PATH-HUNT.md B04, Y13). Checked here, before the build, so a
# drifted payload costs seconds rather than a cargo run.
$payloadManifest = Join-Path -Path $natartosSrc -ChildPath 'manifest.json'
# An absent payload directory is the later required-file check's refusal, not this one's, so
# this block stays out of the way and lets that message stand.
if (Test-Path -LiteralPath $natartosSrc -PathType Container) {
    if (-not (Test-Path -LiteralPath $payloadManifest -PathType Leaf)) {
        throw ('Refusing to package: the natartos payload has no manifest.json at {0}, so nothing can prove what the payload contains.' -f $payloadManifest)
    }
    $payloadDoc = Get-Content -Raw -LiteralPath $payloadManifest | ConvertFrom-Json
    $payloadDeclared = New-Object System.Collections.ArrayList
    if ($payloadDoc.loader) { $null = $payloadDeclared.Add($payloadDoc.loader) }
    foreach ($entry in @($payloadDoc.files)) { if ($entry) { $null = $payloadDeclared.Add($entry) } }
    foreach ($entry in @($payloadDoc.mods)) { if ($entry) { $null = $payloadDeclared.Add($entry) } }
    $payloadProblems = @()
    foreach ($entry in $payloadDeclared) {
        $entryName = [string]$entry.file
        $wantHash = ([string]$entry.sha256).ToLowerInvariant()
        $entryPath = Join-Path -Path $natartosSrc -ChildPath $entryName
        if (-not (Test-Path -LiteralPath $entryPath -PathType Leaf)) {
            $payloadProblems += ('  - {0} is named by the manifest and absent from the payload directory' -f $entryName)
            continue
        }
        if ($wantHash -notmatch '^[0-9a-f]{64}$') {
            $payloadProblems += ('  - {0} declares no usable sha256' -f $entryName)
            continue
        }
        $haveHash = (Get-FileHash -LiteralPath $entryPath -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($haveHash -ne $wantHash) {
            $payloadProblems += ('  - {0} hashes to {1}, the manifest declares {2}' -f $entryName, $haveHash, $wantHash)
        }
    }
    if ($payloadProblems.Count -gt 0) {
        throw ('Refusing to package: {0} artefact(s) in the natartos payload disagree with {1}.{2}{3}{2}A payload whose own manifest does not describe it cannot be shipped as a recovery source.' -f $payloadProblems.Count, $payloadManifest, [Environment]::NewLine, ($payloadProblems -join [Environment]::NewLine))
    }
    Write-Output ('payload: {0} artefacts match the digests in manifest.json' -f $payloadDeclared.Count)
}

# --- build ----------------------------------------------------------------
if (-not $SkipBuild) {
    $buildArgs = @('build', '--offline', '--locked')
    if ($Configuration -eq 'Release') { $buildArgs += '--release' }
    Invoke-CargoBuild -CrateDir $backendRoot -CargoArgs ($buildArgs + @('--bin', 'gogglesctl-backend'))
    Invoke-CargoBuild -CrateDir $uiRoot -CargoArgs ($buildArgs + @('--bin', 'goggles-ui'))
    Invoke-CargoBuild -CrateDir $companionRoot -CargoArgs ($buildArgs + @('--bin', 'g3workbench-device'))
    & (Join-Path $backendRoot 'plugin-sdk\Build-Hello.ps1')
}
else {
    Write-Output 'build: skipped (-SkipBuild); packaging the binaries already in the target trees'
}

# --- preflight ------------------------------------------------------------
# Every required file is checked before the release folder is touched. The list is
# collected first so one run names all of them, not just the first.
$requiredBinaries = @(
    [pscustomobject]@{ Name = 'UI launcher'; Path = (Join-Path -Path $uiTarget -ChildPath $UiExeName) }
    [pscustomobject]@{ Name = 'backend service'; Path = (Join-Path -Path $backendTarget -ChildPath $BackendExeName) }
    [pscustomobject]@{ Name = 'configured-device companion'; Path = (Join-Path -Path $companionTarget -ChildPath $CompanionExeName) }
    [pscustomobject]@{ Name = 'natartos loader'; Path = (Join-Path -Path $natartosSrc -ChildPath $LoaderName) }
    [pscustomobject]@{ Name = 'plugin SDK module'; Path = (Join-Path -Path $pluginSdkOutput -ChildPath $PluginSoName) }
)

$missing = @()
foreach ($item in $requiredBinaries) {
    if (-not (Test-Path -LiteralPath $item.Path -PathType Leaf)) {
        $missing += $item
    }
}
if ($missing.Count -gt 0) {
    $detail = ($missing | ForEach-Object { '  - {0} missing: {1}' -f $_.Name, $_.Path }) -join [Environment]::NewLine
    throw ('Refusing to package: {0} required binary file(s) missing.{1}{2}{1}Rebuild the crate or drop -SkipBuild.' -f $missing.Count, [Environment]::NewLine, $detail)
}

if (-not (Test-Path -LiteralPath $natartosSrc -PathType Container)) {
    throw ('Refusing to package: natartos runtime folder missing: {0}' -f $natartosSrc)
}
if (-not (Test-Path -LiteralPath $pluginSdkOutput -PathType Container)) {
    throw ('Refusing to package: plugin SDK output folder missing: {0}. Run plugin-sdk\Build-Hello.ps1.' -f $pluginSdkOutput)
}

$missingConfigs = @()
foreach ($name in $CheckedInConfigs) {
    $path = Join-Path -Path $natartosSrc -ChildPath $name
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { $missingConfigs += $path }
}
$pluginJsonSource = Join-Path -Path $backendRoot -ChildPath ('plugin-sdk\' + $PluginJsonName)
if (-not (Test-Path -LiteralPath $pluginJsonSource -PathType Leaf)) { $missingConfigs += $pluginJsonSource }
if ($missingConfigs.Count -gt 0) {
    $detail = ($missingConfigs | ForEach-Object { '  - {0}' -f $_ }) -join [Environment]::NewLine
    throw ('Refusing to package: {0} checked-in config file(s) missing.{1}{2}' -f $missingConfigs.Count, [Environment]::NewLine, $detail)
}

# --- licence trees --------------------------------------------------------
# LICENSES\ directories are collected where they exist: the repository and UI trees beside
# the launcher, the backend tree beside the service that links it. Absence is fine. Two
# app-level trees writing the same relative path is not, because one would silently win, so
# that pair is checked before anything is copied.
$licenseTrees = @(
    [pscustomobject]@{ Name = 'repository'; Scope = 'app'; Source = (Join-Path -Path $repoRoot -ChildPath 'LICENSES') }
    [pscustomobject]@{ Name = 'goggles-ui'; Scope = 'app'; Source = (Join-Path -Path $uiRoot -ChildPath 'LICENSES') }
    [pscustomobject]@{ Name = 'goggles-backend'; Scope = 'runtime'; Source = (Join-Path -Path $backendRoot -ChildPath 'LICENSES') }
)
$licenseTreesPresent = @()
$licenseClaims = @{}
foreach ($tree in $licenseTrees) {
    if (-not (Test-Path -LiteralPath $tree.Source -PathType Container)) { continue }
    $licenseTreesPresent += $tree
    $prefixLength = $tree.Source.Length + 1
    foreach ($file in (Get-ChildItem -LiteralPath $tree.Source -Recurse -File -Force)) {
        $claim = $tree.Scope + '/' + $file.FullName.Substring($prefixLength).ToLowerInvariant()
        if ($licenseClaims.ContainsKey($claim) -and $licenseClaims[$claim] -ne $file.FullName) {
            throw ('Refusing to package: LICENSES\ trees disagree about {0} - {1} and {2} - and one would overwrite the other.' -f $file.FullName.Substring($prefixLength), $licenseClaims[$claim], $file.FullName)
        }
        $licenseClaims[$claim] = $file.FullName
    }
}

# --- debug symbols --------------------------------------------------------
# cargo names a PDB after the binary with underscores, not after the name this script gives
# the launcher, so the pair is listed explicitly. A Debug package without them is a debug
# build nobody can debug, which is the failure this refuses rather than ships.
$debugSymbols = @()
if ($Configuration -eq 'Debug') {
    $debugSymbols = @(
        [pscustomobject]@{ Name = 'launcher symbols'; File = 'goggles_ui.pdb'; Source = (Join-Path -Path $uiTarget -ChildPath 'goggles_ui.pdb'); Scope = 'app' }
        [pscustomobject]@{ Name = 'backend symbols'; File = 'gogglesctl_backend.pdb'; Source = (Join-Path -Path $backendTarget -ChildPath 'gogglesctl_backend.pdb'); Scope = 'runtime' }
    )
    $missingSymbols = @($debugSymbols | Where-Object { -not (Test-Path -LiteralPath $_.Source -PathType Leaf) })
    if ($missingSymbols.Count -gt 0) {
        $detail = ($missingSymbols | ForEach-Object { '  - {0} missing: {1}' -f $_.Name, $_.Source }) -join [Environment]::NewLine
        throw ('Refusing to package: -Configuration Debug needs {0} .pdb file(s) and {1} missing.{2}{3}{2}Build the crates without -SkipBuild so cargo writes the symbols, or package -Configuration Release.' -f $debugSymbols.Count, $missingSymbols.Count, [Environment]::NewLine, $detail)
    }
    Write-Output 'debug: launcher is a console-subsystem build (windows_subsystem is set for non-debug only), so a console window stays open beside the UI'
    Write-Output 'debug: dev tools are on in this build (goggles-ui dev_tools = cfg!(debug_assertions)); this is for field debugging, not distribution'
}

# --- stage ----------------------------------------------------------------
# Assembled off to the side and renamed into place at the end, so a failure here never
# leaves a half-built release folder where a complete one used to be.
if (-not (Test-Path -LiteralPath $outRoot -PathType Container)) {
    New-Item -ItemType Directory -Force -Path $outRoot | Out-Null
}
$stamp = [guid]::NewGuid().ToString('N')
$staging = Join-Path -Path $outRoot -ChildPath ('.staging-' + $stamp)

try {
    $runtimeDest = Join-Path -Path $staging -ChildPath 'runtime'
    $natartosDest = Join-Path -Path $runtimeDest -ChildPath 'natartos-dist'
    $pluginSdkDest = Join-Path -Path $staging -ChildPath 'plugin-sdk'
    foreach ($dir in @($staging, $runtimeDest, $natartosDest, $pluginSdkDest)) {
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
    }

    Write-Output ('staging: {0}' -f $staging)

    # Binaries.
    Copy-Item -LiteralPath (Join-Path -Path $uiTarget -ChildPath $UiExeName) -Destination (Join-Path -Path $staging -ChildPath ($AppName + '.exe')) -Force
    Copy-Item -LiteralPath (Join-Path -Path $backendTarget -ChildPath $BackendExeName) -Destination (Join-Path $runtimeDest $PublishedBackendName) -Force
    Copy-Item -LiteralPath (Join-Path -Path $companionTarget -ChildPath $CompanionExeName) -Destination $runtimeDest -Force
    foreach ($notice in $toolyaNotices) {
        Copy-Item -LiteralPath (Join-Path $toolyaSrc $notice) -Destination (Join-Path $runtimeDest "toolya-$notice") -Force
    }

    # natartos runtime folder, then the checked-in configs by name so a missing one is
    # a refusal instead of a silently thinner payload.
    Copy-Item -Path (Join-Path -Path $natartosSrc -ChildPath '*') -Destination $natartosDest -Recurse -Force
    foreach ($name in $CheckedInConfigs) {
        Copy-Item -LiteralPath (Join-Path -Path $natartosSrc -ChildPath $name) -Destination (Join-Path -Path $natartosDest -ChildPath $name) -Force
    }

    # The runtime folder is what the backend resolves platform_dir to, so check it came
    # out whole before the plugin SDK and docs go in beside it.
    $runtimeGaps = @()
    foreach ($item in @($PublishedBackendName, $CompanionExeName, (Join-Path -Path 'natartos-dist' -ChildPath $LoaderName))) {
        if (-not (Test-Path -LiteralPath (Join-Path -Path $runtimeDest -ChildPath $item) -PathType Leaf)) { $runtimeGaps += $item }
    }
    if ($runtimeGaps.Count -gt 0) {
        throw ('Refusing to package: runtime folder came out incomplete, missing {0}.' -f ($runtimeGaps -join ', '))
    }

    # Plugin SDK output, with the checked-in descriptor on top of the built copy.
    Copy-Item -Path (Join-Path -Path $pluginSdkOutput -ChildPath '*') -Destination $pluginSdkDest -Recurse -Force
    Copy-Item -LiteralPath $pluginJsonSource -Destination (Join-Path -Path $pluginSdkDest -ChildPath $PluginJsonName) -Force

    # README and licence material, when it exists. Absence is reported, not fatal.
    $optional = @(
        [pscustomobject]@{ Source = (Join-Path -Path $uiRoot -ChildPath 'README.md'); Dest = (Join-Path -Path $staging -ChildPath 'README.md') }
        [pscustomobject]@{ Source = (Join-Path -Path $repoRoot -ChildPath 'LICENSE'); Dest = (Join-Path -Path $staging -ChildPath 'LICENSE') }
        [pscustomobject]@{ Source = (Join-Path -Path $backendRoot -ChildPath 'README.md'); Dest = (Join-Path -Path $runtimeDest -ChildPath 'README.md') }
    )
    $copiedDocs = @()
    $skippedDocs = @()
    foreach ($item in $optional) {
        if (Test-Path -LiteralPath $item.Source -PathType Leaf) {
            Copy-Item -LiteralPath $item.Source -Destination $item.Dest -Force
            $copiedDocs += $item.Source
        }
        else {
            $skippedDocs += $item.Source
        }
    }
    if ($copiedDocs.Count -gt 0) {
        Write-Output ('docs: {0} README/LICENSE file(s) copied' -f $copiedDocs.Count)
    }
    if ($skippedDocs.Count -gt 0) {
        $shown = @($skippedDocs | ForEach-Object { $_.Substring($repoRoot.Length + 1) })
        Write-Output ('skipped (not present): {0}' -f ($shown -join ', '))
    }

    # LICENSES\ trees, collected where they exist. Copied as trees so the text keeps the
    # file names third-party licence plumbing refers to.
    foreach ($tree in $licenseTreesPresent) {
        $dest = if ($tree.Scope -eq 'app') { Join-Path -Path $staging -ChildPath 'LICENSES' } else { Join-Path -Path $runtimeDest -ChildPath 'LICENSES' }
        New-Item -ItemType Directory -Force -Path $dest | Out-Null
        Copy-Item -Path (Join-Path -Path $tree.Source -ChildPath '*') -Destination $dest -Recurse -Force
        Write-Output ('licences: {0} LICENSES\ tree copied into {1}' -f $tree.Name, $dest.Substring($staging.Length + 1))
    }

    # Debug symbols, beside the binaries they describe.
    foreach ($symbol in $debugSymbols) {
        $dest = if ($symbol.Scope -eq 'app') { Join-Path -Path $staging -ChildPath $symbol.File } else { Join-Path -Path $runtimeDest -ChildPath $symbol.File }
        Copy-Item -LiteralPath $symbol.Source -Destination $dest -Force
    }
    if ($debugSymbols.Count -gt 0) {
        Write-Output ('debug: {0} symbol file(s) copied' -f $debugSymbols.Count)
    }

    # tools\, the scripts needed when the app will not start.
    if ($toolsShipped.Count -gt 0) {
        $toolsDest = Join-Path -Path $staging -ChildPath 'tools'
        New-Item -ItemType Directory -Force -Path $toolsDest | Out-Null
        foreach ($tool in $toolsShipped) {
            Copy-Item -LiteralPath $tool.Source -Destination (Join-Path -Path $toolsDest -ChildPath $tool.Dest) -Force
        }
        Write-Output ('tools: {0} shipped ({1})' -f $toolsShipped.Count, (($toolsShipped | ForEach-Object { 'tools\' + $_.Dest }) -join ', '))
    }
    $startHere = @"
g3workbench $releaseVersion

Open g3workbench.exe. Keep the runtime and tools folders next to it.
Connect the ADB-configured DJI Goggles 3 over USB and open Setup.
Keep adb on PATH. Before installing, run tools\preflight.ps1 -RecordFlightBaseline,
reboot the headset through its normal controls, and reconnect to verify the flight log.
If an install cannot complete, the backend reports the recovery state in Activity.
See runtime\README.md for the recovery workflow and tools\ for the recovery script.

Settings are stored in %APPDATA%\g3workbench. The default log export is in
%LOCALAPPDATA%\g3workbench\logs.

To remove the app, close its window, verify the deployed folder contains g3workbench.exe
and runtime, then remove that deployment folder. This removes files kept inside
that folder. Settings, logs stored outside the deployment, and headset state survive.
"@
    [System.IO.File]::WriteAllText((Join-Path $staging 'START HERE.txt'), $startHere, $utf8NoBom)

    # --- freshness ----------------------------------------------------------
    # A skipped or reused build still has to match its current inputs.
    function Get-NewestWrite {
        param([Parameter(Mandatory = $true)][string[]]$Paths)

        $newestTime = $null
        $newestPath = $null
        foreach ($path in $Paths) {
            if (Test-Path -LiteralPath $path -PathType Container) {
                $candidates = @(Get-ChildItem -LiteralPath $path -Recurse -File -Force)
            }
            elseif (Test-Path -LiteralPath $path -PathType Leaf) {
                $candidates = @(Get-Item -LiteralPath $path)
            }
            else {
                continue
            }
            foreach ($file in $candidates) {
                if ($null -eq $newestTime -or $file.LastWriteTimeUtc -gt $newestTime) {
                    $newestTime = $file.LastWriteTimeUtc
                    $newestPath = $file.FullName
                }
            }
        }
        if ($null -eq $newestTime) { return $null }
        return [pscustomobject]@{ Time = $newestTime; Path = $newestPath }
    }

    $cargoFixFlags = if ($Configuration -eq 'Release') { '--offline --locked --release' } else { '--offline --locked' }

    $freshness = @(
        [pscustomobject]@{
            Label = 'UI launcher'
            Binary = (Join-Path -Path $uiTarget -ChildPath $UiExeName)
            Inputs = @((Join-Path -Path $uiRoot -ChildPath 'src'), (Join-Path -Path $uiRoot -ChildPath 'assets'), (Join-Path -Path $uiRoot -ChildPath 'Cargo.toml'))
            Fix = ('cd "{0}"; cargo build {1} --bin goggles-ui' -f $uiRoot, $cargoFixFlags)
        }
        [pscustomobject]@{
            Label = 'backend service'
            Binary = (Join-Path -Path $backendTarget -ChildPath $BackendExeName)
            Inputs = @((Join-Path -Path $backendRoot -ChildPath 'src'), (Join-Path -Path $backendRoot -ChildPath 'Cargo.toml'))
            Fix = ('cd "{0}"; cargo build {1} --bin gogglesctl-backend' -f $backendRoot, $cargoFixFlags)
        }
        [pscustomobject]@{
            Label = 'configured-device companion'
            Binary = (Join-Path -Path $companionTarget -ChildPath $CompanionExeName)
            Inputs = @((Join-Path $companionRoot 'src'), (Join-Path $companionRoot 'Cargo.toml'), (Join-Path $companionRoot 'Cargo.lock'), (Join-Path $backendRoot 'integrations\toolya\device.rs'), (Join-Path $backendRoot 'src'), (Join-Path $backendRoot 'Cargo.toml'))
            Fix = ('cd "{0}"; cargo build {1} --bin g3workbench-device' -f $companionRoot, $cargoFixFlags)
        }
        [pscustomobject]@{
            Label = 'plugin SDK module'
            Binary = (Join-Path -Path $pluginSdkOutput -ChildPath $PluginSoName)
            Inputs = @((Join-Path -Path $backendRoot -ChildPath 'plugin-sdk'), (Join-Path -Path $backendRoot -ChildPath 'references\natartos-source'))
            Fix = ('cd "{0}"; powershell -NoProfile -File plugin-sdk\Build-Hello.ps1' -f $backendRoot)
        }
        # NOTE: tools\restore.sh is deliberately not in this list. The backend embeds it, so
        # the risk runs the other way - the script being newer than the executable - and that
        # is checked separately below with its own wording.
    )
    $stale = @()
    foreach ($item in $freshness) {
        if (-not (Test-Path -LiteralPath $item.Binary -PathType Leaf)) { continue }
        $newest = Get-NewestWrite -Paths $item.Inputs
        if ($null -eq $newest) { continue }
        $binaryTime = (Get-Item -LiteralPath $item.Binary).LastWriteTimeUtc
        if ($newest.Time -gt $binaryTime) {
            $stale += [pscustomobject]@{
                Label = $item.Label
                Detail = ('{0} ({1:yyyy-MM-ddTHH:mm:ssZ}) is older than {2} ({3:yyyy-MM-ddTHH:mm:ssZ})' -f $item.Binary, $binaryTime, $newest.Path, $newest.Time)
                Fix = $item.Fix
            }
        }
    }

    # The backend embeds integrations\toolya\restore.sh (include_str! in src\backup.rs) and
    # stages those exact bytes to /data/local/tmp at backup time, so tools\restore.sh and the
    # script the app stages are the same file only while the executable is at least as new as
    # the script. Here the newer file is the correct state, which is why this pair is checked
    # in this direction and worded separately from the binaries above.
    $shippedRestore = Join-Path -Path $staging -ChildPath 'tools\restore.sh'
    $stagedBackend = Join-Path -Path $runtimeDest -ChildPath $PublishedBackendName
    if ((Test-Path -LiteralPath $shippedRestore -PathType Leaf) -and (Test-Path -LiteralPath $stagedBackend -PathType Leaf)) {
        $restoreTime = (Get-Item -LiteralPath $shippedRestore).LastWriteTimeUtc
        $backendTime = (Get-Item -LiteralPath $stagedBackend).LastWriteTimeUtc
        if ($restoreTime -gt $backendTime) {
            $stale += [pscustomobject]@{
                Label = 'tools\restore.sh'
                Detail = ('{0} ({1:yyyy-MM-ddTHH:mm:ssZ}) is newer than the backend that embeds and stages it ({2:yyyy-MM-ddTHH:mm:ssZ}) - rebuild the backend so both copies are the same script' -f $shippedRestore, $restoreTime, $backendTime)
                Fix = ('cd "{0}"; cargo build {1} --bin gogglesctl-backend' -f $backendRoot, $cargoFixFlags)
            }
        }
    }

    # Staleness is a refusal, not a note. Reported here - the only place the files are still
    # under the script's control and nothing has been published - because the last time this
    # was a warning the run printed it, shipped the toolya.exe anyway and exited 0. Each entry
    # carries the command that rebuilds it, so the refusal is actionable instead of a puzzle.
    # -AllowStale is the caller saying the staleness is deliberate: it falls through to the
    # same report at the end of the run, packaged and exit 0, worded exactly as it was before.
    if ($stale.Count -gt 0 -and -not $AllowStale) {
        Write-Output ('stale: {0} packaged file(s) do not match the sources that produce them - rebuild before shipping' -f $stale.Count)
        foreach ($item in $stale) {
            Write-Output ('  - {0}: {1}' -f $item.Label, $item.Detail)
        }
        Write-Output ('fix: {0} file(s) to rebuild, then re-run this script without -SkipBuild' -f $stale.Count)
        foreach ($item in $stale) {
            Write-Output ('  - {0}: {1}' -f $item.Label, $item.Fix)
        }
        throw ('Refusing to package: {0} packaged file(s) are older than the sources that produce them. Nothing was published and any previous release folder is untouched. Rebuild with the fix: line(s) above, or pass -AllowStale to package the stale binaries anyway.' -f $stale.Count)
    }

    # --- hashes -----------------------------------------------------------
    $rows = @()
    $payloadRootLength = $staging.Length + 1
    $files = Get-ChildItem -LiteralPath $staging -Recurse -File -Force | Sort-Object -Property FullName
    foreach ($file in $files) {
        $rows += [pscustomobject]@{
            Path = $file.FullName.Substring($payloadRootLength)
            Bytes = [int64]$file.Length
            Sha256 = (Get-Sha256Hex -Path $file.FullName)
        }
    }
    if ($rows.Count -eq 0) {
        throw 'Refusing to package: nothing was copied, so there is no payload to stamp.'
    }

    # --- version stamp ----------------------------------------------------
    # A missing git, an unborn HEAD or an unrelated repository must never fail the
    # package, so the probe runs with stderr folded into the output stream and a
    # relaxed preference, and only a zero exit yields a commit.
    $gitCommit = $null
    $gitTop = $null
    $git = Get-Command -Name 'git' -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($git) {
        $probePreference = $ErrorActionPreference
        $ErrorActionPreference = 'SilentlyContinue'
        try {
            $global:LASTEXITCODE = 0
            $topOut = @(& $git.Source -C $repoRoot rev-parse --show-toplevel 2>&1)
            if ($global:LASTEXITCODE -eq 0 -and $topOut.Count -gt 0) {
                $gitTop = ([string]$topOut[$topOut.Count - 1]).Trim()
                $global:LASTEXITCODE = 0
                $headOut = @(& $git.Source -C $repoRoot rev-parse --verify HEAD 2>&1)
                if ($global:LASTEXITCODE -eq 0 -and $headOut.Count -gt 0) {
                    $gitCommit = ([string]$headOut[$headOut.Count - 1]).Trim()
                }
            }
        }
        finally {
            $ErrorActionPreference = $probePreference
        }
    }
    if (-not $gitCommit) {
        Write-Output 'git: no commit available for this tree; version.json records git_commit as null'
    }

    $buildTime = [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ssZ')
    $manifestFiles = @()
    foreach ($row in $rows) {
        $manifestFiles += [ordered]@{
            path = $row.Path
            bytes = $row.Bytes
            sha256 = $row.Sha256
        }
    }
    $manifest = [ordered]@{
        name = $AppName
        version = $releaseVersion
        configuration = $Configuration
        git_commit = $gitCommit
        git_toplevel = $gitTop
        build_time_utc = $buildTime
        files = $manifestFiles
    }
    $versionJsonPath = Join-Path -Path $staging -ChildPath 'version.json'
    $json = ($manifest | ConvertTo-Json -Depth 6)
    [System.IO.File]::WriteAllText($versionJsonPath, $json + [Environment]::NewLine, $utf8NoBom)

    # The stamp itself is not payload, so it is listed last and excluded from the table.
    $rows += [pscustomobject]@{
        Path = 'version.json'
        Bytes = [int64](Get-Item -LiteralPath $versionJsonPath).Length
        Sha256 = (Get-Sha256Hex -Path $versionJsonPath)
    }

    # --- publish ----------------------------------------------------------
    if (Test-Path -LiteralPath $finalRoot) {
        Write-Output ('replacing previous release folder: {0}' -f $finalRoot)
        Remove-Item -LiteralPath $finalRoot -Recurse -Force
    }
    Move-Item -LiteralPath $staging -Destination $finalRoot

    # Re-hash from the published folder and compare: proves the copy into place kept
    # every byte the table is about to claim.
    $publishedRows = @()
    $finalRootLength = $finalRoot.Length + 1
    $published = Get-ChildItem -LiteralPath $finalRoot -Recurse -File -Force | Sort-Object -Property FullName
    foreach ($file in $published) {
        $publishedRows += [pscustomobject]@{
            Path = $file.FullName.Substring($finalRootLength)
            Bytes = [int64]$file.Length
            Sha256 = (Get-Sha256Hex -Path $file.FullName)
        }
    }
    $tableRows = @($publishedRows | Where-Object { $_.Path -ne 'version.json' })
    $tableRows += @($publishedRows | Where-Object { $_.Path -eq 'version.json' })
    if ($publishedRows.Count -ne $rows.Count) {
        throw ('Packaging integrity check failed: staged {0} file(s), published {1}.' -f $rows.Count, $publishedRows.Count)
    }
    for ($i = 0; $i -lt $rows.Count; $i++) {
        if ($rows[$i].Path -ne $publishedRows[$i].Path -or $rows[$i].Sha256 -ne $publishedRows[$i].Sha256) {
            throw ('Packaging integrity check failed at {0}: staged {1}, published {2}.' -f $rows[$i].Path, $rows[$i].Sha256, $publishedRows[$i].Sha256)
        }
    }

    Write-Output ''
    Write-Output ('release {0} {1}' -f $AppName, $releaseVersion)
    Write-Output ''
    Write-FileTable -Rows $tableRows -Title 'payload'
    Write-Output ''
    if ($stale.Count -gt 0) {
        Write-Output ('stale: {0} packaged file(s) do not match the sources that produce them - rebuild before shipping' -f $stale.Count)
        foreach ($item in $stale) {
            Write-Output ('  - {0}: {1}' -f $item.Label, $item.Detail)
        }
        Write-Output ''
    }
    else {
        Write-Output 'freshness: every packaged binary is newer than the sources that produce it'
        Write-Output ''
    }
    Write-Output ('folder:   {0}' -f $finalRoot)
    Write-Output ('manifest: {0}' -f (Join-Path -Path $finalRoot -ChildPath 'version.json'))
    Write-Output ('launcher: {0}' -f (Join-Path -Path $finalRoot -ChildPath ($AppName + '.exe')))

    exit 0
}
finally {
    # No half-built folder is left behind, whatever happened above.
    if (Test-Path -LiteralPath $staging) {
        Write-Output ('cleanup: removing staging folder {0}' -f $staging)
        Remove-Item -LiteralPath $staging -Recurse -Force -ErrorAction SilentlyContinue
    }
}
