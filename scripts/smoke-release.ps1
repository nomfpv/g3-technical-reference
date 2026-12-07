#Requires -Version 5.1
<#
.SYNOPSIS
    Launch a packaged g3workbench folder from a disposable copy and observe it.

.DESCRIPTION
    The acceptance harness for workorders\A-g3workbench-product.md Done means 3: it takes a
    folder a packaging run produced, copies it into a directory named by a fresh GUID under
    a workspace temp root, starts the launcher from a different working directory with an
    isolated APPDATA and LOCALAPPDATA, and then reports what it saw.

    What it proves, in order:

        1. the folder is a package - g3workbench.exe, version.json and runtime\g3workbench-backend.exe
           are all present, the manifest names g3workbench, and its version is a dotted release
        2. every file the manifest lists is in the copy at the size and SHA-256 it claims
        3. the copy - not the source folder - is what the launcher executes
        4. the window title is `g3workbench <manifest version>`, which is the UI's
           CARGO_PKG_VERSION and the one place a stale title would still be readable
        5. the child is this copy's runtime\g3workbench-backend.exe, not the development
           gogglesctl-backend.exe and not one on PATH, and its parent is the launcher
        6. the first run wrote %APPDATA%\g3workbench\config.json with the default schema, and did
           not create the legacy %APPDATA%\goggles-ui\config.json beside it
        7. closing the main window ends the launcher and the child, each within a bound

    Isolation, and what this never does:

        - The child environment is built from ProcessStartInfo.EnvironmentVariables, which is
          a copy. GOGGLES_BACKEND is removed there and nowhere else. $env: is never written
          and [Environment]::SetEnvironmentVariable is never called, so nothing survives the
          run.
        - No GUI input of any kind is synthesized: no keystrokes, no clicks, no OCR, no
          automation tree. The only window operation is CloseMainWindow, which posts the same
          close the window manager sends when a title bar is clicked.
        - No backend command is sent, no file is pushed to the headset, and no device is
          opened. The harness works with the headset unplugged and cannot mutate it.
        - Nothing is deleted. The GUID run directory, its copies and its captures stay where
          they are and their paths are printed; removing a run is one Remove-Item the caller
          runs on a path it has read.

    Layout of a run, under <WorkspaceRoot>\<guid>:

        package\        copy of -PackagePath; this is what gets launched
        cwd\            the working directory, deliberately not the package folder
        appdata\        APPDATA for the launcher and therefore for the backend
        localappdata\   LOCALAPPDATA, where a manual log export would land
        captures\       environment, window, process tree, config and the check table

.PARAMETER PackagePath
    The packaged folder, normally dist\g3workbench. Refused unless it carries the three payload
    files above and a manifest naming g3workbench.

.PARAMETER WorkspaceRoot
    Temp root the GUID run directory is created under. Created if absent. Defaults to
    g3workbench-smoke in %TEMP%.

.PARAMETER LaunchTimeoutSeconds
    Bound on the wait for the main window and for the backend child. Default 60.

.PARAMETER ExitTimeoutSeconds
    Bound on the wait for the launcher and the child to end after the window closes.
    Default 20.

.PARAMETER ConfigTimeoutSeconds
    Bound on the wait for the first-run settings file. It is written during App::new, so it
    can trail the window by a few hundred milliseconds. Default 10.

.PARAMETER PreflightOnly
    Run the package gate and the manifest hash comparison, print the table, change nothing on
    disk. This is the mode that is safe on a machine with no display and the mode used to
    exercise the refusal path.

.PARAMETER SkipHashCheck
    Skip comparing the copy against the manifest's file table. The gate still checks
    presence.

.PARAMETER KillOnTimeout
    Kill the launcher and the child when a bound expires, instead of leaving them running
    and printing their process ids. Off by default: a hung window is evidence, and the
    caller decides when it is done being read.

.NOTES
    Exit codes: 0 every check passed, 1 a check failed, 2 the folder was refused as a
    package (nothing was copied, nothing was launched).

    Run it from the repository root after packaging:

        powershell -NoProfile -File scripts\smoke-release.ps1 -PackagePath dist\g3workbench

    Add -Verbose to echo each check as it lands. The capture directory is printed last and
    is the first thing to read after a failure.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$PackagePath,

    [string]$WorkspaceRoot = (Join-Path -Path $env:TEMP -ChildPath 'g3workbench-smoke'),

    [ValidateRange(5, 600)]
    [int]$LaunchTimeoutSeconds = 60,

    [ValidateRange(1, 600)]
    [int]$ExitTimeoutSeconds = 20,

    [ValidateRange(1, 300)]
    [int]$ConfigTimeoutSeconds = 10,

    [switch]$PreflightOnly,

    [switch]$SkipHashCheck,

    [switch]$KillOnTimeout
)

$ErrorActionPreference = 'Stop'

# --- the names the acceptance criteria are written against -------------------
# These come from the work order, not from the folder being read: the harness is what draws
# the line between a package and a folder that merely has an exe in it.
$AppName         = 'g3workbench'
$AppExeName      = 'g3workbench.exe'
$BackendExeName  = 'g3workbench-backend.exe'
$BackendRelPath  = 'runtime\g3workbench-backend.exe'
$LegacyExeName   = 'gogglesctl-backend.exe'
$ManifestName    = 'version.json'
$ConfigRelPath   = 'g3workbench\config.json'
$LegacyConfigRel = 'goggles-ui\config.json'
$VersionPattern  = '^\d+\.\d+\.\d+$'

# Removed from the child environment only. GOGGLES_BACKEND would let an override path win
# over the bundled one (transport.rs), which is the whole point of this run; GOGGLES_UI_DEV
# turns on affordances a release build should not be exercising.
$StrippedVariables = @('GOGGLES_BACKEND', 'GOGGLES_UI_DEV')

# --- check table ------------------------------------------------------------
$script:Checks = New-Object System.Collections.ArrayList

function Add-Check {
    param(
        [Parameter(Mandatory = $true)][string]$Id,
        [Parameter(Mandatory = $true)][ValidateSet('PASS', 'FAIL', 'WARN', 'SKIP')][string]$State,
        [Parameter(Mandatory = $true)][string]$Detail
    )
    [void]$script:Checks.Add([pscustomobject]@{ Id = $Id; State = $State; Detail = $Detail })
    switch ($State) {
        'FAIL' { Write-Verbose ('FAIL {0}: {1}' -f $Id, $Detail) }
        'WARN' { Write-Verbose ('WARN {0}: {1}' -f $Id, $Detail) }
        default { Write-Verbose ('{0} {1}: {2}' -f $State, $Id, $Detail) }
    }
}

function Get-FailedChecks {
    return @($script:Checks | Where-Object { $_.State -eq 'FAIL' })
}

function Write-CheckTable {
    $width = 0
    foreach ($check in $script:Checks) {
        if ($check.Id.Length -gt $width) { $width = $check.Id.Length }
    }
    Write-Output ''
    foreach ($check in $script:Checks) {
        Write-Output ('{0}  {1}  {2}' -f $check.State, $check.Id.PadRight($width), $check.Detail)
    }
    Write-Output ''
}

function Get-Sha256Hex {
    param([Parameter(Mandatory = $true)][string]$Path)
    $stream = [System.IO.File]::OpenRead($Path)
    try {
        $sha = [System.Security.Cryptography.SHA256]::Create()
        try {
            $hash = $sha.ComputeHash($stream)
        }
        finally {
            $sha.Dispose()
        }
    }
    finally {
        $stream.Dispose()
    }
    return (($hash | ForEach-Object { $_.ToString('x2') }) -join '')
}

function Get-ProcessTable {
    param([int[]]$ProcessIds = @())
    $rows = @()
    foreach ($id in $ProcessIds) {
        if ($id -le 0) { continue }
        $live = Get-Process -Id $id -ErrorAction SilentlyContinue
        if (-not $live) {
            $rows += ('pid {0}: exited' -f $id)
            continue
        }
        $exe = $null
        try { $exe = $live.Path } catch { $exe = '<path unreadable>' }
        # StartTime throws once the process is gone, which is exactly the case a capture
        # taken during a failure can land on.
        $started = '<unreadable>'
        try { $started = $live.StartTime.ToString('o') } catch { }
        $rows += ('pid {0}: {1} started {2} responding {3} path {4}' -f $id, $live.ProcessName, $started, $live.Responding, $exe)
    }
    if ($rows.Count -eq 0) { $rows = @('no tracked process') }
    return $rows
}

# --- gather the two things every later step needs: the manifest and the paths
$PackageFull = [System.IO.Path]::GetFullPath($PackagePath)
$Refusal = New-Object System.Collections.ArrayList

if (-not (Test-Path -LiteralPath $PackageFull)) {
    [void]$Refusal.Add(('-PackagePath does not exist: {0}' -f $PackageFull))
}
elseif (-not (Test-Path -LiteralPath $PackageFull -PathType Container)) {
    [void]$Refusal.Add(('-PackagePath is not a folder: {0}' -f $PackageFull))
}

if ($Refusal.Count -eq 0) {
    $AppExePath     = Join-Path -Path $PackageFull -ChildPath $AppExeName
    $ManifestPath   = Join-Path -Path $PackageFull -ChildPath $ManifestName
    $BackendPath    = Join-Path -Path $PackageFull -ChildPath $BackendRelPath

    if (-not (Test-Path -LiteralPath $AppExePath -PathType Leaf)) {
        [void]$Refusal.Add(('launcher missing: {0}' -f $AppExePath))
    }
    elseif ((Get-Item -LiteralPath $AppExePath).Length -le 0) {
        [void]$Refusal.Add(('launcher is empty: {0}' -f $AppExePath))
    }

    if (-not (Test-Path -LiteralPath $ManifestPath -PathType Leaf)) {
        [void]$Refusal.Add(('manifest missing: {0}' -f $ManifestPath))
    }

    if (-not (Test-Path -LiteralPath $BackendPath -PathType Leaf)) {
        [void]$Refusal.Add(('bundled backend missing: {0}' -f $BackendPath))
    }

    $Manifest = $null
    if ((Test-Path -LiteralPath $ManifestPath -PathType Leaf)) {
        try {
            $Manifest = (Get-Content -LiteralPath $ManifestPath -Raw -Encoding UTF8 | ConvertFrom-Json)
        }
        catch {
            [void]$Refusal.Add(('manifest is not JSON: {0}' -f $_.Exception.Message))
        }
        if ($Manifest) {
            $manifestName = [string]$Manifest.name
            if ($manifestName -ne $AppName) {
                [void]$Refusal.Add(('manifest names "{0}", not "{1}"' -f $manifestName, $AppName))
            }
            $manifestVersion = [string]$Manifest.version
            if ($manifestVersion -notmatch $VersionPattern) {
                [void]$Refusal.Add(('manifest version "{0}" is not a dotted release' -f $manifestVersion))
            }
        }
    }
}

if ($Refusal.Count -gt 0) {
    Write-Output ''
    Write-Output ('refused: {0} is not a g3workbench package' -f $PackageFull)
    foreach ($reason in $Refusal) {
        Write-Output ('  - {0}' -f $reason)
    }
    Write-Output ''
    Write-Output 'Nothing was copied and nothing was launched.'
    Write-Output ('Expected the folder a packaging run writes, normally: {0}' -f (Join-Path -Path (Split-Path -Path $PSScriptRoot -Parent) -ChildPath 'dist\g3workbench'))
    exit 2
}

$ManifestVersion = [string]$Manifest.version
$ExpectedTitle   = '{0} {1}' -f $AppName, $ManifestVersion
Add-Check -Id 'package' -State 'PASS' -Detail ('{0}: g3workbench.exe, {1}, {2}' -f $PackageFull, $ManifestName, $BackendRelPath)
Add-Check -Id 'manifest' -State 'PASS' -Detail ('name {0}, version {1}' -f $Manifest.name, $ManifestVersion)

# Adg3y payload files. The work order requires START HERE.txt in the folder; a run that
# lacks it still measures the app, so it is a warning with the consequence named rather than
# a refusal that hides every other check.
$adg3y = @(
    @{ Path = 'START HERE.txt'; Why = 'first run, launch and removal text (work order item 3)' }
    @{ Path = 'README.md';      Why = 'launcher documentation (work order item 3)' }
    @{ Path = 'tools\preflight.ps1'; Why = 'the read-only device gate a released folder carries' }
)
foreach ($item in $adg3y) {
    $candidate = Join-Path -Path $PackageFull -ChildPath $item.Path
    if (Test-Path -LiteralPath $candidate -PathType Leaf) {
        Add-Check -Id ('present:{0}' -f $item.Path) -State 'PASS' -Detail $item.Why
    }
    else {
        Add-Check -Id ('present:{0}' -f $item.Path) -State 'WARN' -Detail ('absent - {0}' -f $item.Why)
    }
}

# --- manifest hash comparison ---------------------------------------------
# Run against the source folder, before any copy, so a mismatch is attributed to packaging
# rather than to this script's Copy-Item.
if ($SkipHashCheck) {
    Add-Check -Id 'manifest hashes' -State 'SKIP' -Detail 'disabled by -SkipHashCheck'
}
elseif (-not $Manifest.files) {
    Add-Check -Id 'manifest hashes' -State 'WARN' -Detail 'manifest carries no files table'
}
else {
    $mismatched = New-Object System.Collections.ArrayList
    $missing = New-Object System.Collections.ArrayList
    $checked = 0
    $invalidChars = [System.IO.Path]::GetInvalidPathChars()
    foreach ($entry in $Manifest.files) {
        $rel = [string]$entry.path
        if ([string]::IsNullOrWhiteSpace($rel)) { continue }
        # A path in the table is a relative path inside the folder. Anything else is a
        # packaging fault, reported as one instead of being joined into a bad Test-Path.
        if ($rel.IndexOfAny($invalidChars) -ge 0 -or [System.IO.Path]::IsPathRooted($rel)) {
            [void]$mismatched.Add(('{0}: not a relative path inside the folder' -f ($rel -replace "`r|`n", '<newline>')))
            continue
        }
        $candidate = Join-Path -Path $PackageFull -ChildPath $rel
        if (-not (Test-Path -LiteralPath $candidate -PathType Leaf)) {
            [void]$missing.Add($rel)
            continue
        }
        $item = Get-Item -LiteralPath $candidate
        if ($null -ne $entry.bytes -and [int64]$entry.bytes -ne $item.Length) {
            [void]$mismatched.Add(('{0}: size {1}, manifest {2}' -f $rel, $item.Length, $entry.bytes))
            continue
        }
        $actual = Get-Sha256Hex -Path $candidate
        if ([string]$entry.sha256 -ne $actual) {
            [void]$mismatched.Add(('{0}: sha256 {1}, manifest {2}' -f $rel, $actual, $entry.sha256))
            continue
        }
        $checked++
    }
    if ($missing.Count -gt 0 -or $mismatched.Count -gt 0) {
        $detail = @()
        if ($missing.Count -gt 0) { $detail += ('missing {0}: {1}' -f $missing.Count, ($missing -join ', ')) }
        if ($mismatched.Count -gt 0) { $detail += ('mismatched {0}: {1}' -f $mismatched.Count, ($mismatched -join '; ')) }
        Add-Check -Id 'manifest hashes' -State 'FAIL' -Detail ($detail -join ' | ')
    }
    else {
        Add-Check -Id 'manifest hashes' -State 'PASS' -Detail ('{0} of {1} files match size and SHA-256' -f $checked, $Manifest.files.Count)
    }

    # The two renamed payload files have to be in that table: it is how the folder proves it
    # was stamped rather than hand-assembled.
    $listed = @($Manifest.files | ForEach-Object { [string]$_.path })
    foreach ($required in @($AppExeName, $BackendRelPath, $LegacyExeName)) {
        $isRequired = $required -ne $LegacyExeName
        if ($listed -contains $required) {
            Add-Check -Id ('listed:{0}' -f $required) -State 'PASS' -Detail 'in the manifest file table'
        }
        elseif ($isRequired) {
            Add-Check -Id ('listed:{0}' -f $required) -State 'FAIL' -Detail 'missing from the manifest file table'
        }
        # A stray development backend in the release folder is a warning here; the launch
        # checks below are what prove which one the app picked.
        elseif (Test-Path -LiteralPath (Join-Path -Path $PackageFull -ChildPath $required) -PathType Leaf) {
            Add-Check -Id ('listed:{0}' -f $required) -State 'WARN' -Detail 'development backend is packaged but not listed'
        }
    }
}

if ($PreflightOnly) {
    Add-Check -Id 'launch' -State 'SKIP' -Detail 'disabled by -PreflightOnly'
    Write-CheckTable
    # @() around the call: Get-FailedChecks hands back one object when there is one failure,
    # and a bare .Count on that is not the count.
    if (@(Get-FailedChecks).Count -gt 0) { exit 1 }
    exit 0
}

# --- disposable run directory ---------------------------------------------
if (-not (Test-Path -LiteralPath $WorkspaceRoot -PathType Container)) {
    New-Item -ItemType Directory -Path $WorkspaceRoot -Force | Out-Null
}
$WorkspaceFull = [System.IO.Path]::GetFullPath($WorkspaceRoot)
if (-not (Test-Path -LiteralPath $WorkspaceFull -PathType Container)) {
    Write-Output ('workspace root could not be created: {0}' -f $WorkspaceFull)
    exit 1
}

$RunName = [guid]::NewGuid().ToString('D')
$RunRoot = Join-Path -Path $WorkspaceFull -ChildPath $RunName
$CopyRoot    = Join-Path -Path $RunRoot -ChildPath 'package'
$WorkDir     = Join-Path -Path $RunRoot -ChildPath 'cwd'
$AppDataDir  = Join-Path -Path $RunRoot -ChildPath 'appdata'
$LocalAppDataDir = Join-Path -Path $RunRoot -ChildPath 'localappdata'
$CaptureDir  = Join-Path -Path $RunRoot -ChildPath 'captures'

foreach ($dir in @($RunRoot, $WorkDir, $AppDataDir, $LocalAppDataDir, $CaptureDir)) {
    New-Item -ItemType Directory -Path $dir -Force | Out-Null
}

$LauncherPid = 0
$BackendPid = 0
$Launcher = $null
$Stopwatch = [System.Diagnostics.Stopwatch]::StartNew()
$FailureHold = $null

function Write-Captures {
    param([Parameter(Mandatory = $true)][string]$Destination)

    $checkLines = @()
    foreach ($check in $script:Checks) {
        $checkLines += ('{0}  {1}  {2}' -f $check.State, $check.Id, $check.Detail)
    }
    [System.IO.File]::WriteAllLines((Join-Path -Path $Destination -ChildPath 'checks.txt'), $checkLines)

    $parentOverride = $env:GOGGLES_BACKEND
    if ([string]::IsNullOrEmpty($parentOverride)) { $parentOverride = '<unset>' }

    $envLines = @(
        ('run          {0}' -f $RunRoot)
        ('source       {0}' -f $PackageFull)
        ('copy         {0}' -f $CopyRoot)
        ('cwd          {0}' -f $WorkDir)
        ('APPDATA      {0}' -f $AppDataDir)
        ('LOCALAPPDATA {0}' -f $LocalAppDataDir)
        ('stripped     {0}' -f ($StrippedVariables -join ', '))
        ('parent GOGGLES_BACKEND  {0}' -f $parentOverride)
        ('expected title {0}' -f $ExpectedTitle)
        ('launcher pid {0}' -f $LauncherPid)
        ('backend pid  {0}' -f $BackendPid)
    )
    [System.IO.File]::WriteAllLines((Join-Path -Path $Destination -ChildPath 'environment.txt'), $envLines)

    $processIds = @(@($LauncherPid, $BackendPid) | Where-Object { $_ -gt 0 })
    [System.IO.File]::WriteAllLines((Join-Path -Path $Destination -ChildPath 'processes.txt'), (Get-ProcessTable -ProcessIds $processIds))

    $configFile = Join-Path -Path $AppDataDir -ChildPath $ConfigRelPath
    if (Test-Path -LiteralPath $configFile -PathType Leaf) {
        Copy-Item -LiteralPath $configFile -Destination (Join-Path -Path $Destination -ChildPath 'config.json') -Force
    }
    $legacyConfig = Join-Path -Path $AppDataDir -ChildPath $LegacyConfigRel
    if (Test-Path -LiteralPath $legacyConfig) {
        Copy-Item -LiteralPath $legacyConfig -Destination (Join-Path -Path $Destination -ChildPath 'legacy-config.json') -Force
    }
}

try {
    # --- copy ---------------------------------------------------------------
    Copy-Item -LiteralPath $PackageFull -Destination $CopyRoot -Recurse -Force
    $CopiedLauncher = Join-Path -Path $CopyRoot -ChildPath $AppExeName
    $CopiedBackend  = Join-Path -Path $CopyRoot -ChildPath $BackendRelPath
    if (-not (Test-Path -LiteralPath $CopiedLauncher -PathType Leaf)) {
        Add-Check -Id 'copy' -State 'FAIL' -Detail ('launcher did not arrive at {0}' -f $CopiedLauncher)
        throw 'copy incomplete'
    }
    if (-not (Test-Path -LiteralPath $CopiedBackend -PathType Leaf)) {
        Add-Check -Id 'copy' -State 'FAIL' -Detail ('backend did not arrive at {0}' -f $CopiedBackend)
        throw 'copy incomplete'
    }
    $sourceCount = @(Get-ChildItem -LiteralPath $PackageFull -Recurse -File -Force).Count
    $copyCount = @(Get-ChildItem -LiteralPath $CopyRoot -Recurse -File -Force).Count
    if ($sourceCount -ne $copyCount) {
        Add-Check -Id 'copy' -State 'FAIL' -Detail ('source {0} file(s), copy {1}' -f $sourceCount, $copyCount)
        throw 'copy incomplete'
    }
    Add-Check -Id 'copy' -State 'PASS' -Detail ('{0} file(s) to {1}' -f $copyCount, $CopyRoot)

    # --- launch -------------------------------------------------------------
    $StartInfo = New-Object System.Diagnostics.ProcessStartInfo
    $StartInfo.FileName = $CopiedLauncher
    $StartInfo.WorkingDirectory = $WorkDir
    $StartInfo.UseShellExecute = $false
    $StartInfo.CreateNoWindow = $false
    foreach ($variable in $StrippedVariables) {
        if ($StartInfo.EnvironmentVariables.ContainsKey($variable)) {
            $StartInfo.EnvironmentVariables.Remove($variable)
        }
    }
    $StartInfo.EnvironmentVariables['APPDATA'] = $AppDataDir
    $StartInfo.EnvironmentVariables['LOCALAPPDATA'] = $LocalAppDataDir

    $Launcher = [System.Diagnostics.Process]::Start($StartInfo)
    $LaunchWatch = [System.Diagnostics.Stopwatch]::StartNew()
    $LauncherPid = $Launcher.Id
    $StartedUtc = [DateTime]::UtcNow
    Add-Check -Id 'launch' -State 'PASS' -Detail ('pid {0} from cwd {1}' -f $LauncherPid, $WorkDir)

    # The launcher must be the copy: a run that quietly executed the source folder would pass
    # every later check while proving nothing about relocation.
    $launchedPath = $null
    try { $launchedPath = $Launcher.Path } catch { $launchedPath = $null }
    if (-not $launchedPath) {
        $Launcher.Refresh()
        try { $launchedPath = (Get-Process -Id $LauncherPid -ErrorAction Stop).Path } catch { $launchedPath = $null }
    }
    if ($launchedPath -and ($launchedPath -ieq $CopiedLauncher)) {
        Add-Check -Id 'launcher path' -State 'PASS' -Detail $launchedPath
    }
    elseif ($launchedPath) {
        Add-Check -Id 'launcher path' -State 'FAIL' -Detail ('ran {0}, expected {1}' -f $launchedPath, $CopiedLauncher)
    }
    else {
        Add-Check -Id 'launcher path' -State 'WARN' -Detail 'process path unreadable; pid is the copy per ProcessStartInfo'
    }

    # --- main window --------------------------------------------------------
    $windowDeadline = $StartedUtc.AddSeconds($LaunchTimeoutSeconds)
    $windowTitle = $null
    $windowHandle = [IntPtr]::Zero
    while ([DateTime]::UtcNow -lt $windowDeadline) {
        if ($Launcher.HasExited) { break }
        $Launcher.Refresh()
        $windowHandle = $Launcher.MainWindowHandle
        if ($windowHandle -ne [IntPtr]::Zero) {
            $windowTitle = $Launcher.MainWindowTitle
            if (-not [string]::IsNullOrEmpty($windowTitle)) { break }
        }
        Start-Sleep -Milliseconds 200
    }
    $windowSeconds = $LaunchWatch.Elapsed.TotalSeconds

    if ($Launcher.HasExited) {
        Add-Check -Id 'window' -State 'FAIL' -Detail ('launcher exited before showing a window, code {0}' -f $Launcher.ExitCode)
    }
    elseif ($windowHandle -eq [IntPtr]::Zero) {
        Add-Check -Id 'window' -State 'FAIL' -Detail ('no main window within {0}s' -f $LaunchTimeoutSeconds)
    }
    elseif ([string]::IsNullOrEmpty($windowTitle)) {
        Add-Check -Id 'window' -State 'FAIL' -Detail ('window handle present but title empty after {0:N1}s' -f $windowSeconds)
    }
    else {
        Add-Check -Id 'window' -State 'PASS' -Detail ('handle {0} after {1:N1}s' -f $windowHandle, $windowSeconds)
        # The title is the version witness: main.rs builds it from env!("CARGO_PKG_VERSION"),
        # so a mismatch means the packaged exe and the manifest came from different builds.
        $observed = $windowTitle
        if ($observed -ceq $ExpectedTitle) {
            Add-Check -Id 'title' -State 'PASS' -Detail ('"{0}"' -f $observed)
        }
        else {
            Add-Check -Id 'title' -State 'FAIL' -Detail ('"{0}", expected "{1}" from {2}' -f $observed, $ExpectedTitle, $ManifestName)
        }
    }

    # --- bundled backend child ---------------------------------------------
    if (-not $Launcher.HasExited) {
        $childDeadline = $StartedUtc.AddSeconds($LaunchTimeoutSeconds)
        # Both basenames in one query: the bundled name is what should appear, and the
        # development name is what a precedence regression would produce instead.
        $childFilter = "(Name = '{0}' OR Name = '{1}')" -f $BackendExeName, $LegacyExeName
        $observedChildren = @()
        while ([DateTime]::UtcNow -lt $childDeadline) {
            $observedChildren = @(Get-CimInstance -ClassName Win32_Process -Filter $childFilter -ErrorAction SilentlyContinue)
            if (@($observedChildren | Where-Object { $_.Name -ieq $BackendExeName }).Count -gt 0) { break }
            if ($Launcher.HasExited) { break }
            Start-Sleep -Milliseconds 250
        }
        $backendProcesses = @($observedChildren | Where-Object { $_.Name -ieq $BackendExeName })
        $legacyProcesses  = @($observedChildren | Where-Object { $_.Name -ieq $LegacyExeName })

        # Attribute a backend to this run by its executable, not by its name: a backend from
        # the source folder or another run would otherwise look like a pass.
        $ours = @($backendProcesses | Where-Object {
            $_.ExecutablePath -and ($_.ExecutablePath -ieq $CopiedBackend)
        })
        $others = @($backendProcesses | Where-Object {
            -not $_.ExecutablePath -or ($_.ExecutablePath -ine $CopiedBackend)
        })

        if ($ours.Count -eq 0) {
            $seen = @($observedChildren | ForEach-Object { '{0} (pid {1}, parent {2}, {3})' -f $_.Name, $_.ProcessId, $_.ParentProcessId, $_.ExecutablePath })
            if ($seen.Count -eq 0) { $seen = @('no backend process of either name') }
            Add-Check -Id 'backend path' -State 'FAIL' -Detail ('no child at {0}; saw: {1}' -f $CopiedBackend, ($seen -join '; '))
        }
        elseif ($ours.Count -gt 1) {
            Add-Check -Id 'backend path' -State 'FAIL' -Detail ('{0} backends from the copy running: {1}' -f $ours.Count, (($ours | ForEach-Object { $_.ProcessId }) -join ', '))
            $BackendPid = [int]$ours[0].ProcessId
        }
        else {
            $BackendPid = [int]$ours[0].ProcessId
            Add-Check -Id 'backend path' -State 'PASS' -Detail ('pid {0} at {1}' -f $BackendPid, $ours[0].ExecutablePath)
        }

        if ($others.Count -gt 0) {
            # Not attributed to this run: another install on the machine would look the same,
            # so it is evidence to read rather than a failure of this copy.
            $strays = @($others | ForEach-Object { '{0} pid {1} ({2})' -f $_.Name, $_.ProcessId, $_.ExecutablePath })
            Add-Check -Id 'backend stray' -State 'WARN' -Detail ('g3workbench-backend.exe not from this copy is running: {0}' -f ($strays -join '; '))
        }
        else {
            Add-Check -Id 'backend stray' -State 'PASS' -Detail 'no backend from another location'
        }

        # Parentage: the child is the launcher's, and it is not a development binary standing
        # in for the bundled one.
        $childProcessId = 0
        if ($BackendPid -gt 0) {
            $row = @($backendProcesses | Where-Object { [int]$_.ProcessId -eq $BackendPid })
            if ($row.Count -eq 1) { $childProcessId = [int]$row[0].ParentProcessId }
        }
        if ($childProcessId -eq $LauncherPid) {
            Add-Check -Id 'backend parent' -State 'PASS' -Detail ('parent is launcher pid {0}' -f $LauncherPid)
        }
        elseif ($childProcessId -gt 0) {
            Add-Check -Id 'backend parent' -State 'FAIL' -Detail ('parent pid {0}, launcher pid {1}' -f $childProcessId, $LauncherPid)
        }
        else {
            Add-Check -Id 'backend parent' -State 'SKIP' -Detail 'no attributed child to check'
        }

        if ($BackendPid -gt 0) {
            $childName = [System.IO.Path]::GetFileName($CopiedBackend)
            if ($childName -ieq $BackendExeName -and $childName -ine $LegacyExeName) {
                Add-Check -Id 'backend name' -State 'PASS' -Detail $childName
            }
            else {
                Add-Check -Id 'backend name' -State 'FAIL' -Detail ('running {0}, expected {1}' -f $childName, $BackendExeName)
            }
        }

        # The development binary is the fallback the lookup order still allows beside the app.
        # One started by this launcher means the bundled copy lost precedence.
        $legacyFromUs = @($legacyProcesses | Where-Object { [int]$_.ParentProcessId -eq $LauncherPid })
        if ($legacyFromUs.Count -gt 0) {
            Add-Check -Id 'no dev backend' -State 'FAIL' -Detail ('launcher started {0} pid {1}: the bundled copy lost precedence' -f $LegacyExeName, (($legacyFromUs | ForEach-Object { $_.ProcessId }) -join ', '))
        }
        elseif ($legacyProcesses.Count -gt 0) {
            Add-Check -Id 'no dev backend' -State 'WARN' -Detail ('{0} is running, parent not this launcher' -f $LegacyExeName)
        }
        else {
            Add-Check -Id 'no dev backend' -State 'PASS' -Detail ('no {0} child' -f $LegacyExeName)
        }
    }
    else {
        Add-Check -Id 'backend path' -State 'SKIP' -Detail 'launcher already exited'
    }

    # --- first-run settings -------------------------------------------------
    $configPath = Join-Path -Path $AppDataDir -ChildPath $ConfigRelPath
    $configDeadline = [DateTime]::UtcNow.AddSeconds($ConfigTimeoutSeconds)
    while ([DateTime]::UtcNow -lt $configDeadline -and -not (Test-Path -LiteralPath $configPath -PathType Leaf)) {
        Start-Sleep -Milliseconds 200
    }

    if (-not (Test-Path -LiteralPath $configPath -PathType Leaf)) {
        Add-Check -Id 'first-run config' -State 'FAIL' -Detail ('no settings file at {0} within {1}s' -f $configPath, $ConfigTimeoutSeconds)
    }
    else {
        $raw = Get-Content -LiteralPath $configPath -Raw
        $saved = $null
        try { $saved = $raw | ConvertFrom-Json } catch { $saved = $null }
        if (-not $saved) {
            Add-Check -Id 'first-run config' -State 'FAIL' -Detail ('not JSON: {0}' -f $raw)
        }
        else {
            # config.rs Saved::default: these are the values a fresh profile must carry, and
            # a wrong-typed field would have rejected the file and landed on the same values,
            # so the keys have to exist as well as the values.
            $problems = New-Object System.Collections.ArrayList
            $expected = @{
                backend_path = ''
                platform_dir = ''
                mono_size    = 12.0
                compact      = $false
                drawer_open  = $true
            }
            foreach ($key in $expected.Keys) {
                $member = $saved.PSObject.Properties[$key]
                if (-not $member) {
                    [void]$problems.Add(('missing key {0}' -f $key))
                    continue
                }
                if ($key -eq 'mono_size') {
                    if ([double]$member.Value -ne [double]$expected[$key]) {
                        [void]$problems.Add(('{0} is {1}, expected {2}' -f $key, $member.Value, $expected[$key]))
                    }
                    continue
                }
                if ($member.Value -ne $expected[$key]) {
                    [void]$problems.Add(('{0} is "{1}", expected "{2}"' -f $key, $member.Value, $expected[$key]))
                }
            }
            $accent = $saved.PSObject.Properties['accent']
            if (-not $accent) {
                [void]$problems.Add('missing key accent')
            }
            else {
                $joined = ($accent.Value | ForEach-Object { [int]$_ }) -join ','
                if ($joined -ne '76,141,255') {
                    [void]$problems.Add(('accent is {0}, expected 76,141,255' -f $joined))
                }
            }

            if ($problems.Count -eq 0) {
                Add-Check -Id 'first-run config' -State 'PASS' -Detail ('{0} holds the default schema' -f $configPath)
            }
            else {
                Add-Check -Id 'first-run config' -State 'FAIL' -Detail ($problems -join '; ')
            }
        }
    }

    # The isolated profile must be fresh, so a legacy file appearing beside the new one means
    # the app wrote it rather than imported it.
    $legacyPath = Join-Path -Path $AppDataDir -ChildPath $LegacyConfigRel
    if (Test-Path -LiteralPath $legacyPath) {
        Add-Check -Id 'no legacy config' -State 'FAIL' -Detail ('goggles-ui\config.json was created at {0}' -f $legacyPath)
    }
    else {
        Add-Check -Id 'no legacy config' -State 'PASS' -Detail 'profile holds only g3workbench\config.json'
    }

    # --- close the window ---------------------------------------------------
    if ($Launcher.HasExited) {
        Add-Check -Id 'window close' -State 'SKIP' -Detail 'launcher already exited'
        Add-Check -Id 'launcher exit' -State 'FAIL' -Detail 'launcher stopped before the close was requested'
        Add-Check -Id 'backend exit' -State 'SKIP' -Detail 'child check depends on a running launcher'
    }
    else {
        $closeSent = $false
        $closeError = $null
        try {
            $closeSent = $Launcher.CloseMainWindow()
        }
        catch {
            $closeError = $_.Exception.Message
        }
        if ($closeSent) {
            Add-Check -Id 'window close' -State 'PASS' -Detail ('WM_CLOSE posted to pid {0}' -f $LauncherPid)
        }
        else {
            $detail = 'CloseMainWindow returned false'
            if ($closeError) { $detail = $detail + ': ' + $closeError }
            Add-Check -Id 'window close' -State 'FAIL' -Detail $detail
        }

        $stopwatchClose = [System.Diagnostics.Stopwatch]::StartNew()
        $exitDeadline = [DateTime]::UtcNow.AddSeconds($ExitTimeoutSeconds)
        while ([DateTime]::UtcNow -lt $exitDeadline -and -not $Launcher.HasExited) {
            Start-Sleep -Milliseconds 200
        }
        $launcherExited = $Launcher.HasExited
        $launcherSeconds = $stopwatchClose.Elapsed.TotalSeconds

        if ($launcherExited) {
            # WaitForExit populates ExitCode for a process started by this session.
            [void]$Launcher.WaitForExit(5000)
            Add-Check -Id 'launcher exit' -State 'PASS' -Detail ('exited code {0} after {1:N1}s' -f $Launcher.ExitCode, $launcherSeconds)
        }
        else {
            Add-Check -Id 'launcher exit' -State 'FAIL' -Detail ('still running {0}s after the close; pid {1}' -f $ExitTimeoutSeconds, $LauncherPid)
        }

        if ($BackendPid -gt 0) {
            $childDeadline = [DateTime]::UtcNow.AddSeconds($ExitTimeoutSeconds)
            $childAlive = $true
            while ([DateTime]::UtcNow -lt $childDeadline) {
                $childAlive = [bool](Get-Process -Id $BackendPid -ErrorAction SilentlyContinue)
                if (-not $childAlive) { break }
                Start-Sleep -Milliseconds 200
            }
            if ($childAlive) {
                Add-Check -Id 'backend exit' -State 'FAIL' -Detail ('child pid {0} still running {1}s after the close' -f $BackendPid, $ExitTimeoutSeconds)
            }
            else {
                Add-Check -Id 'backend exit' -State 'PASS' -Detail ('child pid {0} ended with the window' -f $BackendPid)
            }
        }
        else {
            Add-Check -Id 'backend exit' -State 'SKIP' -Detail 'no attributed child pid'
        }

        # Belt and braces: a copy of the backend that escaped job cleanup would still show up
        # here even if its pid changed.
        $leftover = @(Get-CimInstance -ClassName Win32_Process -Filter ("Name = '{0}'" -f $BackendExeName) -ErrorAction SilentlyContinue |
            Where-Object { $_.ExecutablePath -and ($_.ExecutablePath -ieq $CopiedBackend) })
        if ($leftover.Count -eq 0) {
            Add-Check -Id 'no leftover child' -State 'PASS' -Detail 'no backend from the copy remains'
        }
        else {
            Add-Check -Id 'no leftover child' -State 'FAIL' -Detail ('{0} backend(s) from the copy survive: {1}' -f $leftover.Count, (($leftover | ForEach-Object { $_.ProcessId }) -join ', '))
        }
    }
}
catch {
    $FailureHold = $_.Exception.Message
    if (-not ($script:Checks | Where-Object { $_.State -eq 'FAIL' })) {
        Add-Check -Id 'run' -State 'FAIL' -Detail $FailureHold
    }
}
finally {
    $Stopwatch.Stop()

    $failed = @(Get-FailedChecks)
    if ($failed.Count -gt 0 -and $KillOnTimeout) {
        foreach ($id in @($LauncherPid, $BackendPid) | Where-Object { $_ -gt 0 } | Select-Object -Unique) {
            $live = Get-Process -Id $id -ErrorAction SilentlyContinue
            if ($live) {
                try { $live.Kill(); Write-Output ('killed pid {0} (-KillOnTimeout)' -f $id) } catch { Write-Output ('could not kill pid {0}: {1}' -f $id, $_.Exception.Message) }
            }
        }
    }

    try {
        Write-Captures -Destination $CaptureDir
        Add-Check -Id 'captures' -State 'PASS' -Detail $CaptureDir
    }
    catch {
        Add-Check -Id 'captures' -State 'WARN' -Detail ('could not write captures: {0}' -f $_.Exception.Message)
    }

    Write-CheckTable
    $failed = @(Get-FailedChecks)
    $elapsed = $Stopwatch.Elapsed.TotalSeconds
    if ($failed.Count -eq 0) {
        Write-Output ('result: PASS in {0:N1}s - {1}' -f $elapsed, $ExpectedTitle)
    }
    else {
        Write-Output ('result: FAIL in {0:N1}s - {1} check(s) failed' -f $elapsed, $failed.Count)
        foreach ($check in $failed) {
            Write-Output ('  - {0}: {1}' -f $check.Id, $check.Detail)
        }
    }
    Write-Output ''
    Write-Output ('source:   {0}' -f $PackageFull)
    Write-Output ('run:      {0}' -f $RunRoot)
    Write-Output ('captures: {0}' -f $CaptureDir)
    if ($FailureHold) { Write-Output ('note:     {0}' -f $FailureHold) }

    $stillRunning = @(@($LauncherPid, $BackendPid) | Where-Object { $_ -gt 0 } | Select-Object -Unique |
        Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue })
    if ($stillRunning.Count -gt 0) {
        Write-Output ''
        Write-Output ('still running - stop them before the next run: {0}' -f (($stillRunning | ForEach-Object { 'Stop-Process -Id {0}' -f $_ }) -join '; '))
    }

    if ($failed.Count -gt 0) { exit 1 }
    exit 0
}
