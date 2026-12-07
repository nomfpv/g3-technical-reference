#Requires -Version 5.1
<#
.SYNOPSIS
    Compatibility entry point. Builds the shipped folder through scripts\package-release.ps1.

.DESCRIPTION
    Thin wrapper, kept so existing commands and documentation that invoke
    goggles-backend\Build-Distribution.ps1 still work. Every build, freshness, payload,
    licence, staging and integrity step lives in the repository's
    scripts\package-release.ps1; this file only locates it, pins its output and forwards
    the switches the caller gave. Nothing is built or copied here.

    Output is fixed to this crate's dist folder:

        <repo>\reference\goggles-backend\dist\g3workbench\
            g3workbench.exe
            runtime\g3workbench-backend.exe
            runtime\g3workbench-device.exe
            runtime\natartos-dist\
            tools\preflight.ps1
            tools\restore.sh
            ...

    The launcher path is printed as the last line, matching what this wrapper used to
    print. The packager assembles in a staging folder and renames it into place only after
    every file is copied and hashed, so a failed run leaves the previous dist\g3workbench
    intact.

    Older copies of this script wrote dist\Goggles 3 Control and copied a toolya.exe.
    That folder is not read, not reused and not deleted: it stays where it is, as does
    anything else already sitting in either dist folder. Only dist\g3workbench is replaced.

    The UI crate path is not a parameter any more. The packager derives
    reference\goggles-ui and reference\goggles-backend from the
    repository layout, so -UiRoot is accepted for compatibility and ignored with a notice.

.PARAMETER Version
    Optional release-version assertion. Must match the UI Cargo manifest version, which is
    otherwise inferred. A mismatch refuses before anything is built.

.PARAMETER Configuration
    Cargo profile to package. Release (default) is what ships; Debug packages, copies the
    two .pdb files and prints the console-window and dev-tools caveats.

.PARAMETER SkipBuild
    Package the binaries already in the target trees and skip the cargo and LLVM builds.

.PARAMETER AllowStale
    Package binaries older than their sources. A dry run over a tree that is about to be
    rebuilt, never a release someone will install.

.PARAMETER RequireLicense
    Refuse when the repository has no root LICENSE or a tools\ script is missing.

.PARAMETER UiRoot
    Accepted for compatibility with the old signature and ignored. The packager derives
    the UI crate from the repository layout.

.EXAMPLE
    powershell -NoProfile -File Build-Distribution.ps1

.EXAMPLE
    powershell -NoProfile -File Build-Distribution.ps1 -SkipBuild -AllowStale

.EXAMPLE
    powershell -NoProfile -File Build-Distribution.ps1 -Version 0.1.0 -RequireLicense
#>
[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [string]$Version,

    [ValidateSet('Release', 'Debug')]
    [string]$Configuration,

    [switch]$SkipBuild,

    [switch]$AllowStale,

    [switch]$RequireLicense,

    [string]$UiRoot
)

$ErrorActionPreference = 'Stop'

$repositoryRoot = [System.IO.Path]::GetFullPath((Join-Path -Path $PSScriptRoot -ChildPath '..\..'))
$packager = Join-Path -Path $repositoryRoot -ChildPath 'scripts\package-release.ps1'
if (-not (Test-Path -LiteralPath $packager -PathType Leaf)) {
    throw ('Refusing to package: scripts\package-release.ps1 is missing at {0}. This wrapper has no build or copy logic of its own; run it from a full checkout.' -f $packager)
}

# dist\ here, so the packager writes dist\g3workbench and leaves dist\Goggles 3 Control alone.
$outRoot = Join-Path -Path $PSScriptRoot -ChildPath 'dist'

if ($PSBoundParameters.ContainsKey('UiRoot')) {
    Write-Output ('notice: -UiRoot is ignored; {0} derives the UI crate from the repository layout' -f (Split-Path -Leaf $packager))
}

$forward = @{ OutDir = $outRoot }
foreach ($name in 'Version', 'Configuration') {
    if ($PSBoundParameters.ContainsKey($name)) { $forward[$name] = $PSBoundParameters[$name] }
}
foreach ($name in 'SkipBuild', 'AllowStale', 'RequireLicense') {
    if ($PSBoundParameters[$name]) { $forward[$name] = $true }
}

& $packager @forward
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}

$launcher = Join-Path -Path (Join-Path -Path $outRoot -ChildPath 'g3workbench') -ChildPath 'g3workbench.exe'
if (-not (Test-Path -LiteralPath $launcher -PathType Leaf)) {
    throw ('Packaging returned without a launcher at {0}.' -f $launcher)
}
Write-Output $launcher
