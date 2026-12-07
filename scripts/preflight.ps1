<#
.SYNOPSIS
    Standalone preflight gate for the DJI Goggles 3. Nothing may be written to the
    headset unless every check below reports PASS.

.DESCRIPTION
    docs/INSTALL-ORDERING.md and docs/STORAGE-MAP.md both prove the pipeline performs
    none of these checks: there is no free-space measurement anywhere before a write,
    no firmware comparison, no flight-log/reboot precondition and no half-installed
    guard. This script is the missing gate. It is read-only: it never reboots, never
    writes to /vendor, /data or /blackbox, and never runs `safe`, `install`, `push`,
    `uninstall` or `recover`.

    Each check returns PASS, FAIL or UNKNOWN. UNKNOWN is never treated as PASS. Any
    FAIL or UNKNOWN sets the exit code to 1. A check waived by -SkipSpace reports
    SKIP, which is neither PASS nor FAIL, and is counted separately.

    Read-only commands only, all sourced:
      1 device presence   FIRMWARE-PIN.md:22 (nusb 0x2CA3/0x0020), device.rs:12
      2 ADB + root        device.rs:87-98 (observe), device.rs:64-69 (exec_probe)
      3 firmware identity FIRMWARE-PIN.md:43,55 (getprop ro.build.display.id, device.rs:99)
                          expected pin FIRMWARE-PIN.md:1 (v01.00.1600)
      4 free space        STORAGE-MAP.md:25 (the df -k command), STORAGE-MAP.md:214-219 (floors)
      5 active flight log STORAGE-MAP.md:179 (identify), :182 (reboot closes it)
      6 bootcount         BRICK-RISK.md:113,141 + STARTUP-MAP.md:21 (4-byte LE u32, safe at >=5)
      7 half-installed    BRICK-RISK.md:138-142 (reference loop, manifest last, partial tree)
                          + the host half: every bundled artefact hashes to the digest its
                          manifest declares (PREFLIGHT-AUDIT.md:55, package.rs:128-141)
      8 free space/mount  STORAGE-MAP.md:213 (2,535,475 B payload), :228 (headroom rule),
                          :21 (df reports the mount in its last field)
      9 flight log closed STORAGE-MAP.md:168-172 (what "closed" means), :183 (the reads that
                          settle it), DVR-PATH.md:105 (an active log is not safe to delete)

    PROOF OF WHAT WAS ACTUALLY RUN
    The commands below were executed on this workstation (Windows 10, PowerShell 5.1,
    Git Bash) while writing this script. Device-side commands could not run: no goggles
    were attached, so every one of them is reported with the prefix UNVERIFIED-DEVICE.
      Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -match "VID_2CA3&PID_0020" }
          -> 0 objects (23 USB nodes present overall, none matching)
      adb version
          -> Android Debug Bridge version 1.0.41 / Version 37.0.2-16765528
      adb devices
          -> header only, rc=0, 28 bytes captured
      adb shell 'id -u'
          -> rc=1, stderr "adb.exe: no devices/emulators found" (proves the EAP=Stop
             interaction noted in ConvertTo-ArgString / Invoke-Capture below)
      adb -s NOSUCHSERIAL exec-out cat /data/.natartos_bootcount
          -> rc=-1, stderr "error: device 'NOSUCHSERIAL' not found"
    Shell-string transport was proven byte-exact, not assumed: the df/awk command built
    by this script was handed to a child process and read back from its argv with
    "identical=True" against the docs/STORAGE-MAP.md:25 literal.
      sum of the 12 file sizes manifest.json names under references/natartos-offline
          -> 2,535,475 B, byte-identical to the figure at STORAGE-MAP.md:213 (the
             script recomputes it rather than trusting the document)
    Commands marked UNVERIFIED-DEVICE in the table have never been run by anyone here.

.PARAMETER Json
    Emit one JSON document on stdout instead of the table. Exit code is unchanged.

.PARAMETER SkipSpace
    Waive checks 4 and 8. Both rows report SKIP, a warning is printed, and the ENOSPC risk
    that STORAGE-MAP.md:7 documents is explicitly not covered.

.PARAMETER Bundle
    Read a different offline bundle when grading row 7's byte half. Defaults to
    references/natartos-offline. Exists so the byte comparison can be mutation-tested
    against a scratch copy, the way restore-check.ps1 takes -Path.

.PARAMETER PnpFixture
    Test-only. Read the PnP instance ids from a JSON file instead of asking
    Get-PnpDevice, so row 1's identity rule can be exercised with no headset attached
    (scripts/test-preflight-identity.ps1). The fixture replaces discovery only: the adb
    half of the gate still has to name the same serial, so a fixture cannot open the
    gate by itself. Every use prints a warning and is named in row 1's command cell.

.PARAMETER RecordFlightBaseline
    Read the identified headset's active flight log and save its boot id, index
    and markers on Windows. Reboot the headset through its normal controls, then
    run preflight again or retry installation. This mode does not reboot the
    headset, run the exec probe, or modify any device file.

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\preflight.ps1

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\preflight.ps1 -Json -SkipSpace
#>
[CmdletBinding()]
param(
    [switch]$Json,
    [switch]$SkipSpace,
    [string]$Bundle = '',
    [string]$PnpFixture = '',
    [switch]$RecordFlightBaseline
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'preflight-flight.ps1')

$profileRoot = $env:LOCALAPPDATA
if ([string]::IsNullOrWhiteSpace($profileRoot)) { $profileRoot = [System.IO.Path]::GetTempPath() }
$flightBaselinePath = Join-Path $profileRoot 'g3workbench\preflight\flight-baseline.json'
$flightEvidenceCommand = 'tools\preflight.ps1 -RecordFlightBaseline, then reboot the same headset and retry'

# ---------------------------------------------------------------------------------
# Device constants. One block, each value with the command or document that produced
# it. Do not scatter these numbers through the checks.
# ---------------------------------------------------------------------------------
$VID_HEX            = '2CA3'                          # FIRMWARE-PIN.md:22, device.rs:12
$PID_HEX            = '0020'                          # FIRMWARE-PIN.md:22, device.rs:12
# Row 1's node filter. USB composite parents are USB\VID_<v>&PID_<p>\<iSerial>; the
# interface children insert &MI_nn before the last backslash, so anchoring the form and
# reading only the last segment is what separates the headset from its own interfaces.
$PNP_PARENT_PATTERN = '^USB\\VID_' + $VID_HEX + '&PID_' + $PID_HEX + '\\([^\\]+)$'
$PIN_PROPERTY       = 'ro.build.display.id'           # device.rs:99
$PIN_EXPECTED       = 'v01.00.1600'                   # FIRMWARE-PIN.md:1, :29
$PIN_BUILD          = 1600                            # FIRMWARE-PIN.md:1
# Three more reads that decide whether $PIN_PROPERTY is describing the BOOTED build.
# FIRMWARE-PIN.md:240 names all four as the set that settles the property question, and
# FIRMWARE-PIN.md:81 is the vendor's own test: it compares ro.build.version.incremental.
# workorders/F-safe-install.md §3.0 is the reason a matching display.id is not enough on
# its own: the panel value comes from /data/upgrade/device_info.json, which survives a
# failed update, so a staged update can display the new version while running the old one.
$INCREMENTAL_PROPERTY = 'ro.build.version.incremental' # FIRMWARE-PIN.md:56, :81
$FINGERPRINT_PROPERTY = 'ro.build.fingerprint'         # FIRMWARE-PIN.md:240
$SLOT_PROPERTY        = 'ro.boot.slot_suffix'          # SLOT-MODEL.md:26, :91
# The literals the vendor's own bootstrap accepts. FIRMWARE-PIN.md:92 records them from
# docs/FEATURE-HINTS.md:59, and grades the set INFERRED-by-documentation because the
# source file it cites is not in this tree. That grade is why a value outside it is
# UNKNOWN here rather than FAIL: absence from an inferred set is not proof of wrong
# firmware, but it is also not proof of the pin, so the row refuses instead of passing.
$PIN_ACCEPTED         = @('38460', 'v01.00.1600', '01.00.1600')
# Bytes measured against blocks are not the whole budget: write_file stages a sibling temp
# and renames (device.rs:55-60), so every artefact also costs a file record. STORAGE-MAP.md:228
# counts "directory/inode slack" in the 8 MiB floor but nothing ever measured it.
$INODE_SLACK        = 16                              # markers, dirs, probe + status files
$ROOT_PATH          = '/vendor/natartos'              # device.rs:7
$MANIFEST_PATH      = '/vendor/natartos/manifest.json'      # device.rs:154
$LOADER_PATH        = '/vendor/natartos/natartos_loader.so' # package.rs:128
$INJECT_PATH        = '/vendor/natartos/inject.sh'          # package.rs:132
$BOOT_PATH          = '/data/.natartos_bootcount'     # device.rs:8
$STATUS_PATH        = '/data/.natartos_status'        # STORAGE-MAP.md:82
$DISABLED_PATH      = '/data/.natartos_disabled'      # device.rs:9
$SAFE_THRESHOLD     = 5                               # STARTUP-MAP.md:21 (count >= 5 -> safe)
$LOG_ROOT           = '/blackbox/system/sys_perf'     # STORAGE-MAP.md:126
$FLOOR_VENDOR_KB    = 8192                            # STORAGE-MAP.md:214 (8 MiB)
$FLOOR_DATA_TMP_KB  = 32768                           # STORAGE-MAP.md:216 (32 MiB)
$EXIT_MARKER        = '__GOGGLESCTL_EXIT='            # device.rs:26-27
# The offline bundle is what a manual recovery pushes and what an install stages from.
# package.rs:128-141 pins these same bytes through include_bytes!; this is the host side of
# that pin, and the only half of row 7 answerable with no headset attached.
$BUNDLE_DEFAULT     = Join-Path -Path (Split-Path -Path $PSScriptRoot -Parent) -ChildPath 'reference\goggles-backend\references\natartos-offline'

# ---------------------------------------------------------------------------------
# Native invocation. Windows argument quoting is done here rather than by the call
# operator, because one command in this file (the df/awk measurement) contains double
# quotes that the call operator would strip.
# ---------------------------------------------------------------------------------
function ConvertTo-ArgString {
    param([string[]]$Argv)
    $parts = @()
    foreach ($a in $Argv) {
        if ($a -ne '' -and $a -notmatch '[\s"]') {
            $parts += $a
        }
        else {
            $esc = $a
            $esc = $esc -replace '(\\+)"', '$1$1\"'
            $esc = $esc -replace '"', '\"'
            $parts += ('"' + $esc + '"')
        }
    }
    return ($parts -join ' ')
}

function Invoke-Capture {
    param(
        [string]$File,
        [string[]]$Argv
    )
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $File
    $psi.Arguments = (ConvertTo-ArgString $Argv)
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $proc = [System.Diagnostics.Process]::Start($psi)
    $ms = New-Object System.IO.MemoryStream
    $proc.StandardOutput.BaseStream.CopyTo($ms)
    $errText = $proc.StandardError.ReadToEnd()
    $proc.WaitForExit()
    return [pscustomobject]@{
        ExitCode = $proc.ExitCode
        Bytes    = $ms.ToArray()
        Stderr   = $errText
    }
}

function Invoke-Adb {
    param([string[]]$Argv)
    return (Invoke-Capture -File $script:AdbPath -Argv $Argv)
}

function Get-CaptureText {
    param($Capture)
    return [System.Text.Encoding]::UTF8.GetString($Capture.Bytes)
}

# The backend wraps every device script in a subshell and appends an exit marker
# (device.rs:26-27). Transcribed here verbatim except for two transport-only edits,
# both of which are semantically identical on the device shell:
#   - the newline that terminates the subshell is written as ';'
#   - "$r" is written as $r (the value is always digits, so word splitting is a no-op)
function New-CheckedScript {
    param([string]$Script)
    return '( ' + $Script + ' ); r=$?; printf ''\n__GOGGLESCTL_EXIT=%s\n'' $r'
}

function Invoke-CheckedShell {
    param(
        [string]$Serial,
        [string]$Script
    )
    $wrapped = New-CheckedScript -Script $Script
    $capture = Invoke-Adb -Argv @('-s', $Serial, 'shell', $wrapped)
    $text = Get-CaptureText -Capture $capture
    $idx = $text.LastIndexOf($EXIT_MARKER)
    $body = $null
    $exit = $null
    if ($idx -ge 0) {
        $body = $text.Substring(0, $idx).Trim()
        $exit = $text.Substring($idx + $EXIT_MARKER.Length).Trim()
    }
    return [pscustomobject]@{
        TransportExit = $capture.ExitCode
        Stderr        = $capture.Stderr.Trim()
        Raw           = $text.Trim()
        Body          = $body
        DeviceExit    = $exit
        Marker        = ($idx -ge 0)
    }
}

function Read-FlightObservation {
    param([string]$Serial)
    if ([string]::IsNullOrEmpty($Serial)) { return $null }
    $probe = Invoke-CheckedShell -Serial $Serial -Script $FlightObservationScript
    if ($probe.TransportExit -ne 0 -or -not $probe.Marker -or $probe.DeviceExit -ne '0') {
        return $null
    }
    ConvertFrom-FlightObservation -Body $probe.Body
}

function Save-FlightBaseline {
    param([string]$Serial, $Observation)
    $baseline = [ordered]@{
        Serial  = $Serial
        BootId  = $Observation.BootId
        Index   = $Observation.Index
        Markers = @($Observation.Markers)
    }
    $dir = Split-Path -Parent $flightBaselinePath
    [void][System.IO.Directory]::CreateDirectory($dir)
    $tempPath = Join-Path $dir ([guid]::NewGuid().ToString('N') + '.tmp')
    try {
        [System.IO.File]::WriteAllText($tempPath, ($baseline | ConvertTo-Json -Compress))
        if ([System.IO.File]::Exists($flightBaselinePath)) {
            [System.IO.File]::Replace($tempPath, $flightBaselinePath, $null)
        }
        else {
            [System.IO.File]::Move($tempPath, $flightBaselinePath)
        }
    }
    finally {
        [System.IO.File]::Delete($tempPath)
    }
}

# ---------------------------------------------------------------------------------
# Result collection
# ---------------------------------------------------------------------------------
$script:Rows = New-Object System.Collections.ArrayList
$script:Warnings = New-Object System.Collections.ArrayList
$script:AdbPath = $null
$script:AdbVersion = 'not found'

function Add-Row {
    param(
        [int]$Id,
        [string]$Check,
        [string]$Result,
        [string]$Observed,
        [string]$Command = '',
        [string]$DeviceCommand = '',
        [string]$Note = ''
    )
    $null = $script:Rows.Add([pscustomobject]@{
        id             = $Id
        check          = $Check
        result         = $Result
        observed       = $Observed
        command        = $Command
        device_command = $DeviceCommand
        note           = $Note
    })
}

function Format-CommandCell {
    param($Row)
    $parts = @()
    if (([string]$Row.command) -ne '') { $parts += [string]$Row.command }
    if (([string]$Row.device_command) -ne '') { $parts += ('UNVERIFIED-DEVICE: ' + [string]$Row.device_command) }
    if ($parts.Count -eq 0) { return '(none)' }
    return ($parts -join '  ||  ')
}

# df reports the mount point in its last field, so two paths share a filesystem exactly when
# their rows name the same mount point (STORAGE-MAP.md:21). The row is keyed by the path that
# was asked about, because a path and its mount point are different strings: df -k /vendor on
# a shared device answers mount=/data, and matching "/vendor" against "/data" finds nothing.
function Resolve-MountRow {
    param($Rows, [string]$Path)
    foreach ($c in $Rows) {
        if ([string]$c.path -eq $Path) { return $c }
    }
    return $null
}

# A path that does not exist yet still lives on a mount. A fresh headset has no
# /vendor/natartos, so df errors on it and the row would be UNKNOWN for ever; walking up to
# the nearest ancestor df did answer resolves the same filesystem without guessing.
function Resolve-MountForPath {
    param($Rows, [string]$Path)
    $candidate = $Path
    while ($true) {
        $row = Resolve-MountRow -Rows $Rows -Path $candidate
        if ($null -ne $row) { return $row }
        if ($candidate -eq '/' -or $candidate -eq '') { return $null }
        $trimmed = $candidate.TrimEnd('/')
        $cut = $trimmed.LastIndexOf('/')
        if ($cut -le 0) { $candidate = '/' } else { $candidate = $trimmed.Substring(0, $cut) }
    }
}

# ---------------------------------------------------------------------------------
# 1. Device present and identified - discovery half
# ---------------------------------------------------------------------------------
# The headset enumerates as one physical USB composite device: a parent node whose
# instance id is the bare VID/PID followed by the iSerial string, and one or more
# interface children that carry "&MI_" in the same position
# (USB\VID_2CA3&PID_0020&MI_01\<instance>). Only the parent carries the serial and only
# the parent is the headset - every MI child is an interface on it. A substring match on
# VID/PID alone therefore also matches the children, so the old "exactly one node" rule
# failed on one attached headset. The pattern is anchored to the parent form instead, and
# the serial is the last path segment of that form only ($PNP_PARENT_PATTERN, constants).
$pnpCommand = 'Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -match "' + $PNP_PARENT_PATTERN + '" }'
$pnpParents = @()
$pnpError = $null
if ($PnpFixture -ne '') {
    # Test-only seam (see .PARAMETER PnpFixture). Accepts a JSON array of instance id
    # strings, or of objects carrying an InstanceId property, so the same document shape
    # can describe a parent, its MI children, or neither.
    $fixturePath = [System.IO.Path]::GetFullPath($PnpFixture)
    $pnpCommand = 'PnpFixture: ' + $fixturePath
    $null = $script:Warnings.Add('PnpFixture in use (' + $fixturePath + '): row 1 read instance ids from a file, not from Get-PnpDevice. The gate is not open on that evidence alone.')
    try {
        $fixtureIds = @()
        $fixtureDoc = Get-Content -LiteralPath $fixturePath -Raw -ErrorAction Stop | ConvertFrom-Json
        foreach ($entry in @($fixtureDoc)) {
            if ($null -eq $entry) { continue }
            if ($entry -is [string]) { $fixtureIds += $entry }
            else { $fixtureIds += [string]$entry.InstanceId }
        }
        foreach ($instanceId in $fixtureIds) {
            if ($instanceId -match $PNP_PARENT_PATTERN) {
                $pnpParents += [pscustomobject]@{ InstanceId = $instanceId; Serial = $matches[1] }
            }
        }
    }
    catch { $pnpError = $_.Exception.Message }
}
else {
    try {
        $presentIds = @(Get-PnpDevice -PresentOnly -ErrorAction Stop | ForEach-Object { [string]$_.InstanceId })
        foreach ($instanceId in $presentIds) {
            if ($instanceId -match $PNP_PARENT_PATTERN) {
                $pnpParents += [pscustomobject]@{ InstanceId = $instanceId; Serial = $matches[1] }
            }
        }
    }
    catch { $pnpError = $_.Exception.Message }
}

# ---------------------------------------------------------------------------------
# adb discovery (host side; ran here)
# ---------------------------------------------------------------------------------
$adbCmd = Get-Command adb -ErrorAction SilentlyContinue
if ($null -ne $adbCmd) {
    $script:AdbPath = $adbCmd.Source
    $verCapture = Invoke-Adb -Argv @('version')
    $verText = Get-CaptureText -Capture $verCapture
    $firstLine = ($verText -split "`r?`n") | Where-Object { $_.Trim() -ne '' } | Select-Object -First 1
    if ($null -ne $firstLine) { $script:AdbVersion = $firstLine.Trim() }
}

$devicesCommand = 'adb devices'
$adbSerials = @()
$adbReachable = $false
if ($null -ne $script:AdbPath) {
    $devCapture = Invoke-Adb -Argv @('devices')
    $devText = Get-CaptureText -Capture $devCapture
    foreach ($line in ($devText -split "`r?`n")) {
        if ($line -match '^\s*(\S+)\s+device\s*$') { $adbSerials += $matches[1] }
    }
    $adbReachable = $true
}

# ---------------------------------------------------------------------------------
# 1. Device present and identified - verdict
# ---------------------------------------------------------------------------------
# Every row below 1 addresses the headset by serial, so the serial is established here
# once and never inferred later: one physical parent node, a usable iSerial on it, and
# exactly one adb device whose serial is that same string compared case-insensitively.
# Nothing else opens the gate. $serialForDevice stays null in every other state, which
# is what keeps rows 2 to 9 from emitting a shell or exec-out to a serial that was never
# proven to be the goggles.
$idVerdict = 'UNKNOWN'
$idSerial = $null
$idObserved = ''
$idNote = ''
$authorizedAdb = $null
if ($adbSerials.Count -eq 1) { $authorizedAdb = [string]$adbSerials[0] }

if ($null -ne $pnpError) {
    $idVerdict = 'PNP-ERROR'
    $idObserved = 'Get-PnpDevice failed: ' + $pnpError
}
elseif ($pnpParents.Count -eq 0) {
    $idVerdict = 'ABSENT'
    $idObserved = 'no PnP parent node for USB\VID_' + $VID_HEX + '&PID_' + $PID_HEX + ' (goggles not attached)'
    if ($adbSerials.Count -eq 1) {
        # The old rule adopted this serial. An unrelated device on adb is not the headset
        # and is never addressed as if it were; it is named here so the reader sees it.
        $idObserved += '; the one adb device ' + $authorizedAdb + ' is not the goggles'
    }
    elseif ($adbSerials.Count -gt 1) {
        $idObserved += '; ' + $adbSerials.Count + ' unrelated adb devices (' + ($adbSerials -join ', ') + ') are not the goggles'
    }
}
elseif ($pnpParents.Count -gt 1) {
    $idVerdict = 'AMBIGUOUS-PNP'
    $idObserved = 'ambiguous: ' + $pnpParents.Count + ' matching parent nodes - ' + (($pnpParents | ForEach-Object { $_.InstanceId }) -join ', ') + ' (backend requires exactly one)'
}
elseif ([string]$pnpParents[0].Serial -eq '') {
    $idVerdict = 'NO-PNP-SERIAL'
    $idObserved = 'parent node ' + $pnpParents[0].InstanceId + ' carries no usable iSerial'
    $idNote = 'a parent with no iSerial cannot be paired with an adb serial'
}
elseif ($null -eq $script:AdbPath) {
    $idVerdict = 'NO-ADB'
    $idObserved = 'parent serial=' + $pnpParents[0].Serial + '; adb was not found on PATH, so the authorized serial is unknown'
    $idNote = 'the parent is attached but adb cannot name it; install platform-tools and re-run'
}
elseif ($adbSerials.Count -eq 0) {
    $idVerdict = 'NO-ADB-DEVICE'
    $idObserved = 'parent serial=' + $pnpParents[0].Serial + '; adb devices reports 0 devices (rc=' + $devCapture.ExitCode + ')'
    $idNote = 'the parent is attached but adb does not list it; enable adb on the headset or check the driver'
}
elseif ($adbSerials.Count -gt 1) {
    $idVerdict = 'AMBIGUOUS-ADB'
    $idObserved = 'ambiguous: ' + $adbSerials.Count + ' adb devices (' + ($adbSerials -join ', ') + ') - backend requires exactly one'
    $idNote = 'pick one device: the backend addresses one headset at a time'
}
elseif ($authorizedAdb -ne $pnpParents[0].Serial) {
    $idVerdict = 'MISMATCH'
    $idObserved = 'pnp serial=' + $pnpParents[0].Serial + '; sole adb serial=' + $authorizedAdb + ' - the two must name the same headset ignoring case'
    $idNote = 'the sole adb serial is not this headset; applying -s to it would address whatever else is plugged in'
}
else {
    $idVerdict = 'PASS'
    $idSerial = $authorizedAdb
    $idObserved = 'parent=' + $pnpParents[0].InstanceId + '; serial=' + $idSerial + ' (pnp iSerial and adb serial agree, case-insensitive)'
}

$row1Result = 'UNKNOWN'
if ($idVerdict -eq 'PASS') { $row1Result = 'PASS' }
elseif ($idVerdict -ne 'PNP-ERROR') { $row1Result = 'FAIL' }
Add-Row -Id 1 -Check 'Device present / identified' -Result $row1Result `
    -Observed $idObserved -Command $pnpCommand -Note $idNote

if ($RecordFlightBaseline) {
    if ($PnpFixture) { throw 'Recording the flight baseline requires physical USB discovery.' }
    if ($idVerdict -ne 'PASS') { throw "Cannot record a flight baseline. $idObserved" }
    $activeFlight = Read-FlightObservation -Serial $idSerial
    if ($null -eq $activeFlight -or $activeFlight.Markers -notcontains "cur_flight_is_$($activeFlight.Index)") {
        throw 'Cannot record a flight baseline. The current boot, index and matching active marker must be readable.'
    }
    Save-FlightBaseline -Serial $idSerial -Observation $activeFlight
    Write-Output "Recorded active flight $($activeFlight.Index) for $idSerial at $flightBaselinePath."
    Write-Output 'Reboot the same headset through its normal controls, reconnect, then retry preflight or installation.'
    exit 0
}

# ---------------------------------------------------------------------------------
# 2. ADB reachability and root - the probe the backend actually runs
# ---------------------------------------------------------------------------------
$uidScript = 'id -u'
$execProbePath = '/data/local/tmp/gogglesctl-exec-preflight'
# device.rs:64-69 verbatim except "$p" -> $p (fixed path, no spaces or glob characters)
$execProbeScript = "umask 077; p=$execProbePath; if (set -C; printf '#!/system/bin/sh\nexit 0\n' > `$p); then chmod 700 `$p && `$p; r=`$?; rm -f `$p; printf '%s' `$r; else printf 125; fi"

# The probe is addressed by serial, so it only runs once row 1 proved which serial is the
# headset. Everything else is reported as unprobed: the row keeps its position and its
# schema, and no shell is sent to a serial that the identity gate did not name.
if ($idVerdict -ne 'PASS') {
    $probeResult = 'UNKNOWN'
    $probeNote = 'not probed: device identity is ' + $idVerdict + ' - no shell was sent'
    if (@('AMBIGUOUS-PNP', 'NO-PNP-SERIAL', 'AMBIGUOUS-ADB', 'MISMATCH', 'NO-ADB', 'NO-ADB-DEVICE') -contains $idVerdict) {
        $probeResult = 'FAIL'
        if ($idVerdict -eq 'NO-ADB-DEVICE') { $probeResult = 'UNKNOWN' }
    }
    Add-Row -Id 2 -Check 'ADB reachable / root' -Result $probeResult `
        -Observed ($idVerdict + ': ' + $idObserved + ' - the uid/exec probe was not sent') `
        -Command $devicesCommand `
        -DeviceCommand ('adb -s <serial> shell "' + (New-CheckedScript -Script $uidScript) + '"') `
        -Note $probeNote
}
else {
    $serial = $idSerial
    $uidProbe = Invoke-CheckedShell -Serial $serial -Script $uidScript
    if (-not $uidProbe.Marker) {
        Add-Row -Id 2 -Check 'ADB reachable / root' -Result 'UNKNOWN' `
            -Observed ('no ' + $EXIT_MARKER + ' marker; stderr=' + $uidProbe.Stderr + '; raw=' + $uidProbe.Raw) `
            -Command $devicesCommand `
            -DeviceCommand ('adb -s ' + $serial + ' shell "' + (New-CheckedScript -Script $uidScript) + '"')
    }
    elseif ($uidProbe.DeviceExit -ne '0') {
        Add-Row -Id 2 -Check 'ADB reachable / root' -Result 'FAIL' `
            -Observed ('device command returned status ' + $uidProbe.DeviceExit + ': ' + $uidProbe.Body) `
            -Command $devicesCommand `
            -DeviceCommand ('adb -s ' + $serial + ' shell "' + (New-CheckedScript -Script $uidScript) + '"')
    }
    else {
        $execProbe = Invoke-CheckedShell -Serial $serial -Script $execProbeScript
        $execValue = $null
        if ($execProbe.Marker) { $execValue = $execProbe.Body }
        $uidIsRoot = ($uidProbe.Body -eq '0')
        $execOk = ($execValue -eq '0')
        $observed = 'uid=' + $uidProbe.Body + ' (' + $(if ($uidIsRoot) { 'root' } else { 'NOT root' }) + ')' +
                    '; exec_probe=' + $(if ($null -eq $execValue) { 'no answer' } elseif ($execValue -eq '0') { '0 (exec ok)' } elseif ($execValue -eq '125') { '125 (probe file could not be created)' } else { $execValue + ' (exec refused)' })
        $result2 = 'PASS'
        $note2 = ''
        if (-not $uidIsRoot) { $result2 = 'FAIL'; $note2 = 'Effective uid is not zero (device.rs:41)' }
        elseif (-not $execOk -and $execValue -match '^\d+$') { $result2 = 'FAIL'; $note2 = 'ADB shell cannot execute a file in /data/local/tmp (device.rs:64-69)' }
        elseif ($null -eq $execValue) { $result2 = 'UNKNOWN'; $note2 = 'exec probe gave no marker' }
        Add-Row -Id 2 -Check 'ADB reachable / root' -Result $result2 -Observed $observed `
            -Command $devicesCommand `
            -DeviceCommand ('adb -s ' + $serial + ' shell "' + (New-CheckedScript -Script $uidScript) + '" then "' + (New-CheckedScript -Script $execProbeScript) + '"') `
            -Note $note2
    }
}

# Only a PASS on row 1 names a serial. An absent headset, an ambiguous one, an adb list
# that does not contain it and a serial that disagrees all leave this null, which is the
# single switch every remaining row reads before it considers talking to the device.
$serialForDevice = $idSerial

# ---------------------------------------------------------------------------------
# 3. Firmware identity - the booted build, not the value the panel is showing
# ---------------------------------------------------------------------------------
# workorders/F-safe-install.md §3.0: the version on screen comes from
# /data/upgrade/device_info.json, which survives a failed update, so a unit whose update
# did not land can display the new version while still running the old firmware. Reading
# ro.build.display.id alone therefore cannot distinguish "running the pin" from "staged to
# the pin" - that is BRICK-PATH-HUNT.md Y17. Three more reads settle it, and all of them
# are carried in one shell so a partial failure shows up as an empty field rather than as
# a missing row: the incremental the vendor itself compares (FIRMWARE-PIN.md:81), the
# fingerprint that carries the same field independently (FIRMWARE-PIN.md:240), and the
# booted slot (SLOT-MODEL.md:26, :91).
$propNames = @($PIN_PROPERTY, $INCREMENTAL_PROPERTY, $FINGERPRINT_PROPERTY, $SLOT_PROPERTY)
$propsScript = 'for p in ' + ($propNames -join ' ') + '; do printf ''%s=%s\n'' $p "$(getprop $p 2>/dev/null)"; done; true'
$pinDeviceCommand = 'adb -s <serial> shell "' + (New-CheckedScript -Script $propsScript) + '"'
if ($null -eq $serialForDevice) {
    if ($null -eq $script:AdbPath) {
        Add-Row -Id 3 -Check 'Firmware identity' -Result 'UNKNOWN' -Observed ('adb not found on PATH; expected pin=' + $PIN_EXPECTED) -DeviceCommand $pinDeviceCommand
    }
    else {
        Add-Row -Id 3 -Check 'Firmware identity' -Result 'UNKNOWN' `
            -Observed ('no device serial available; expected pin=' + $PIN_EXPECTED + '; actual value not read') `
            -DeviceCommand $pinDeviceCommand
    }
}
else {
    $propProbe = Invoke-CheckedShell -Serial $serialForDevice -Script $propsScript
    $propMap = @{}
    foreach ($name in $propNames) { $propMap[$name] = '' }
    if ($propProbe.Marker -and $propProbe.DeviceExit -eq '0') {
        foreach ($line in ($propProbe.Body -split "`r?`n")) {
            if ($line -match '^(\S+)=(.*)$') { $propMap[$matches[1]] = $matches[2].Trim() }
        }
    }
    $display = $propMap[$PIN_PROPERTY]
    $incremental = $propMap[$INCREMENTAL_PROPERTY]
    $fingerprint = $propMap[$FINGERPRINT_PROPERTY]
    $slot = $propMap[$SLOT_PROPERTY]
    $readText = 'display.id=' + $(if ($display -eq '') { '(unreadable)' } else { $display }) +
                '; incremental=' + $(if ($incremental -eq '') { '(unreadable)' } else { $incremental }) +
                '; fingerprint=' + $(if ($fingerprint -eq '') { '(unreadable)' } else { $fingerprint }) +
                '; slot_suffix=' + $(if ($slot -eq '') { '(unreadable)' } else { $slot })

    if ($display -eq '') {
        Add-Row -Id 3 -Check 'Firmware identity' -Result 'UNKNOWN' `
            -Observed ('display.id unreadable; expected=' + $PIN_EXPECTED + '; stderr=' + $propProbe.Stderr) `
            -DeviceCommand $pinDeviceCommand
    }
    else {
        $pinResult = 'UNKNOWN'
        $pinNote = ''
        if ($display -ieq $PIN_EXPECTED) { $pinResult = 'PASS' }
        elseif ($display -match '(\d+)\.(\d+)\.(\d+)') {
            $build = [int]$matches[3]
            if ($build -eq $PIN_BUILD) { $pinResult = 'PASS' }
            elseif ($build -gt $PIN_BUILD) { $pinResult = 'FAIL'; $pinNote = 'newer than the pin; no recovery path exists in this build (FIRMWARE-PIN.md:163)' }
            else { $pinResult = 'FAIL'; $pinNote = 'older than the pin (FIRMWARE-PIN.md:161)' }
        }
        else {
            $pinNote = 'build string is not a vXX.XX.NNNN form; cannot classify'
        }

        # A matching display.id on its own is not evidence of a booted build (§3.0). It is
        # only a pass when the other three reads exist and agree with it.
        if ($pinResult -eq 'PASS') {
            $fpIncremental = $null
            if ($fingerprint -ne '') {
                # Android fingerprint layout: brand/product/device:release/id/incremental:type/tags
                $fpParts = $fingerprint.Split(':')
                if ($fpParts.Count -ge 2) {
                    $fpSegments = $fpParts[1].Split('/')
                    if ($fpSegments.Count -ge 3 -and $fpSegments[2] -ne '') { $fpIncremental = $fpSegments[2] }
                }
            }
            if ($incremental -eq '') {
                $pinResult = 'UNKNOWN'
                $pinNote = 'display.id matches the pin but ro.build.version.incremental is unreadable, so the staged-update state cannot be excluded (F-safe-install.md §3.0)'
            }
            elseif ($fingerprint -eq '') {
                $pinResult = 'UNKNOWN'
                $pinNote = 'display.id matches the pin but ro.build.fingerprint is unreadable; a matching string may describe a staged image (F-safe-install.md §3.0)'
            }
            elseif ($null -eq $fpIncremental) {
                $pinResult = 'UNKNOWN'
                $pinNote = 'fingerprint did not parse into its brand/product/device:release/id/incremental form, so it cannot corroborate the incremental read'
            }
            elseif ($fpIncremental -ne $incremental) {
                $pinResult = 'FAIL'
                $pinNote = 'two independent reads of the same field disagree: fingerprint says incremental ' + $fpIncremental + ', the property says ' + $incremental + '. That is the staged-update state F-safe-install.md §3.0 describes, so a matching display.id is not a pass (BRICK-PATH-HUNT.md Y17)'
            }
            elseif ($PIN_ACCEPTED -notcontains $incremental) {
                # The reads agree with each other but neither carries a documented accepted
                # literal. Refuse: display.id is the property a staged update can fake, and
                # the vendor tests the incremental instead (FIRMWARE-PIN.md:81).
                $pinResult = 'UNKNOWN'
                $pinNote = 'display.id matches the pin and the fingerprint corroborates incremental=' + $incremental + ', but that value is outside the documented accepted set (' + ($PIN_ACCEPTED -join ', ') + '; FIRMWARE-PIN.md:92, INFERRED). Which property carries the pin on this unit is UNKNOWN (FIRMWARE-PIN.md §7.1), so the booted build is unproven and the gate refuses'
            }
            elseif ($slot -eq '') {
                $pinResult = 'UNKNOWN'
                $pinNote = 'build identity agrees, but ro.boot.slot_suffix is unreadable, so which slot is booted - and therefore which firmware a rollback would land on - is unestablished (SLOT-MODEL.md:26, :91)'
            }
        }
        Add-Row -Id 3 -Check 'Firmware identity' -Result $pinResult `
            -Observed ($readText + '; expected=' + $PIN_EXPECTED) `
            -DeviceCommand $pinDeviceCommand -Note $pinNote
    }
}

# ---------------------------------------------------------------------------------
# 4. Free space
# ---------------------------------------------------------------------------------
# docs/STORAGE-MAP.md:25, quoted verbatim.
$dfScript = @'
df -k /vendor/natartos /data/local/tmp /blackbox /tmp 2>/dev/null | awk 'NR>1{printf "%-28s total_kb=%-10s avail_kb=%-10s mount=%s\n",$1,$2,$4,$6}'; true
'@
$dfScript = $dfScript.Trim()
$dfDeviceCommand = 'adb -s <serial> shell "' + (New-CheckedScript -Script $dfScript) + '"'

if ($SkipSpace) {
    $msg = 'Space check waived by -SkipSpace. ENOSPC mid-write risk (STORAGE-MAP.md:7) is NOT covered by this run.'
    $null = $script:Warnings.Add($msg)
    Add-Row -Id 4 -Check 'Free space' -Result 'SKIP' -Observed ('WAIVED by -SkipSpace; floors not measured (' + $FLOOR_VENDOR_KB + '/' + $FLOOR_DATA_TMP_KB + ' KiB)') `
        -DeviceCommand $dfDeviceCommand -Note 'waived at operator request'
}
elseif ($null -eq $serialForDevice) {
    Add-Row -Id 4 -Check 'Free space' -Result 'UNKNOWN' `
        -Observed ('no device serial; avail_kb not measured; floors are ' + $FLOOR_VENDOR_KB + ' KiB on /vendor/natartos and ' + $FLOOR_DATA_TMP_KB + ' KiB on /data/local/tmp') `
        -DeviceCommand $dfDeviceCommand
}
else {
    $dfProbe = Invoke-CheckedShell -Serial $serialForDevice -Script $dfScript
    $dfRows = @()
    if ($dfProbe.Marker -and $dfProbe.DeviceExit -eq '0') {
        foreach ($line in ($dfProbe.Body -split "`r?`n")) {
            if ($line -match 'total_kb=(\d+)\s+avail_kb=(\d+)\s+mount=(\S+)') {
                $dfRows += [pscustomobject]@{
                    total = [int64]$matches[1]
                    avail = [int64]$matches[2]
                    mount = $matches[3]
                }
            }
        }
    }
    if ($dfRows.Count -eq 0) {
        Add-Row -Id 4 -Check 'Free space' -Result 'UNKNOWN' `
            -Observed ('df returned no parseable rows; raw=[' + $dfProbe.Body + '] stderr=' + $dfProbe.Stderr) `
            -DeviceCommand $dfDeviceCommand
    }
    else {
        $floors = @(
            [pscustomobject]@{ Path = '/vendor/natartos';   Floor = $FLOOR_VENDOR_KB;   Cited = 'STORAGE-MAP.md:214' },
            [pscustomobject]@{ Path = '/data/local/tmp';    Floor = $FLOOR_DATA_TMP_KB; Cited = 'STORAGE-MAP.md:216' },
            [pscustomobject]@{ Path = '/blackbox';          Floor = $null;              Cited = 'STORAGE-MAP.md:219 (floor UNKNOWN)' },
            [pscustomobject]@{ Path = '/tmp';               Floor = $null;              Cited = 'no documented floor' }
        )
        $spaceResult = 'PASS'
        $spaceNotes = New-Object System.Collections.ArrayList
        $observedParts = @()
        foreach ($f in $floors) {
            $dfRow = $null
            foreach ($candidate in $dfRows) {
                if ($f.Path -eq $candidate.mount -or $f.Path.StartsWith($candidate.mount.TrimEnd('/') + '/')) {
                    if ($null -eq $dfRow -or $candidate.mount.Length -gt $dfRow.mount.Length) { $dfRow = $candidate }
                }
            }
            if ($null -eq $dfRow) {
                if ($null -ne $f.Floor) {
                    $spaceResult = 'UNKNOWN'
                    $null = $spaceNotes.Add($f.Path + ': no df row, floor ' + $f.Floor + ' KiB cannot be evaluated')
                }
                $observedParts += ($f.Path + ' avail_kb=? mount=?')
            }
            else {
                $mountNote = 'mount=' + $dfRow.mount
                if ($null -ne $f.Floor) {
                    $state = 'ok'
                    if ($dfRow.avail -lt $f.Floor) {
                        $state = 'BELOW floor'
                        if ($spaceResult -ne 'UNKNOWN') { $spaceResult = 'FAIL' }
                        $null = $spaceNotes.Add($f.Path + ': avail_kb=' + $dfRow.avail + ' below floor ' + $f.Floor + ' KiB (short ' + ($f.Floor - $dfRow.avail) + ' KiB) [' + $f.Cited + ']')
                    }
                    $observedParts += ($f.Path + ' avail_kb=' + $dfRow.avail + ' floor=' + $f.Floor + ' ' + $state + ' (' + $mountNote + ')')
                }
                else {
                    $observedParts += ($f.Path + ' avail_kb=' + $dfRow.avail + ' floor=UNKNOWN (informational, ' + $mountNote + ')')
                }
            }
        }
        Add-Row -Id 4 -Check 'Free space' -Result $spaceResult -Observed ($observedParts -join '; ') `
            -DeviceCommand $dfDeviceCommand -Note (($spaceNotes | ForEach-Object { $_ }) -join '; ')
        # mount identity, STORAGE-MAP.md:26-33: does /vendor/natartos share a mount with /data?
        $vendorRow = $dfRows | Where-Object { '/vendor/natartos'.StartsWith($_.mount.TrimEnd('/') + '/') -or $_.mount -eq '/vendor/natartos' } | Select-Object -First 1
        $dataTmpRow = $dfRows | Where-Object { '/data/local/tmp'.StartsWith($_.mount.TrimEnd('/') + '/') -or $_.mount -eq '/data/local/tmp' } | Select-Object -First 1
        if ($null -ne $vendorRow -and $null -ne $dataTmpRow -and $vendorRow.mount -eq $dataTmpRow.mount) {
            $null = $script:Warnings.Add('/vendor/natartos and /data/local/tmp share mount ' + $vendorRow.mount + ': runtime consumers compete with the install for the same free blocks (STORAGE-MAP.md:38-40).')
        }
    }
}

# ---------------------------------------------------------------------------------
# 5. Active flight log
# ---------------------------------------------------------------------------------
# Use one live observation for both flight rows. The saved observation establishes
# which log was active before the reboot. Neither row performs any cleanup.
$currentFlight = Read-FlightObservation -Serial $serialForDevice
$savedFlight = $null
if ($currentFlight -and (Test-Path -LiteralPath $flightBaselinePath -PathType Leaf)) {
    try {
        $savedFlight = Get-Content -LiteralPath $flightBaselinePath -Raw | ConvertFrom-Json
    }
    catch {
        $null = $script:Warnings.Add('Cannot read the saved flight baseline: ' + $_.Exception.Message)
    }
}
$flightClosure = Get-FlightClosure -Serial $serialForDevice -Current $currentFlight -Baseline $savedFlight
$flightState = 'The current flight index and markers could not be read.'
if ($currentFlight) {
    $expectedMarker = "cur_flight_is_$($currentFlight.Index)"
    if ($currentFlight.Markers -contains $expectedMarker) {
        $flightState = "Current flight $($currentFlight.Index) has marker $expectedMarker and stays protected."
    }
    else {
        $flightState = "Current index $($currentFlight.Index) was read without its matching active marker."
    }
}
Add-Row -Id 5 -Check 'Active flight log' -Result $flightClosure.Result -Observed $flightState `
    -DeviceCommand $flightEvidenceCommand -Note 'The install uses only the available space measured by rows 4 and 8.'

# ---------------------------------------------------------------------------------
# Shared tree observation - consumed by row 6 and row 7
# ---------------------------------------------------------------------------------
# Lifted out of row 7 so row 6 can reason about it. An absent bootcount only means "no
# trial ever started" when the loader that writes it is also absent; if the loader is on
# disk and the counter is missing, the launcher failed before incrementing and the absence
# proves nothing (BRICK-PATH-HUNT.md Y09). One device round trip now serves both rows.
$treeScript = 'for p in ' + $LOADER_PATH + ' ' + $INJECT_PATH + ' ' + $MANIFEST_PATH + '; do if [ -e $p ]; then printf ''%s=1\n'' $p; else printf ''%s=0\n'' $p; fi; done; printf ''entries=%s\n'' $(ls ' + $ROOT_PATH + ' 2>/dev/null | wc -l); true'
$treeDeviceCommand = 'adb -s <serial> shell "' + $treeScript + '"'
$treeFlags = @{}
$treeEntries = $null
$treeRaw = ''
$treeStderr = ''
$treeObserved = $false
if ($null -ne $serialForDevice) {
    $treeCapture = Invoke-Adb -Argv @('-s', $serialForDevice, 'shell', $treeScript)
    $treeRaw = Get-CaptureText -Capture $treeCapture
    $treeStderr = $treeCapture.Stderr.Trim()
    foreach ($line in ($treeRaw -split "`r?`n")) {
        # Trimmed: a carriage return left on the line would defeat the "=0|1$" anchor below,
        # and the row would report a parse failure on a transport that is merely CRLF.
        # entries= is tested FIRST because "entries=0" and "entries=1" also satisfy the
        # flag pattern below, which would swallow the artefact count into the flag map and
        # leave the count null - that made row 7 report "listing did not parse" on any tree
        # holding 0 or 1 entries, i.e. exactly the fresh device it is supposed to clear.
        $clean = $line.Trim()
        if ($clean -match '^entries=(\d+)$') { $treeEntries = [int]$matches[1] }
        elseif ($clean -match '^(\S+)=(0|1)$') { $treeFlags[$matches[1]] = $matches[2] }
    }
    $treeObserved = ($treeFlags.ContainsKey($LOADER_PATH) -and $treeFlags.ContainsKey($MANIFEST_PATH) -and $null -ne $treeEntries)
}
# Three-valued on purpose. $null means "not observed", which a caller must not read as
# "no loader on disk" - silence is not absence.
$loaderOnDisk = $null
if ($treeObserved) { $loaderOnDisk = ($treeFlags[$LOADER_PATH] -eq '1') }

# ---------------------------------------------------------------------------------
# 6. Bootcount / previous install left incomplete
# ---------------------------------------------------------------------------------
$bootDeviceCommand = 'adb -s <serial> exec-out cat ' + $BOOT_PATH + '  (4 bytes, LE u32; then exec-out cat ' + $STATUS_PATH + ')'
if ($null -eq $serialForDevice) {
    Add-Row -Id 6 -Check 'Bootcount / last install' -Result 'UNKNOWN' `
        -Observed ('counter not read; previous install state unknown (' + $BOOT_PATH + ', safe at >= ' + $SAFE_THRESHOLD + ')') `
        -DeviceCommand $bootDeviceCommand
}
else {
    $bootCapture = Invoke-Adb -Argv @('-s', $serialForDevice, 'exec-out', 'cat', $BOOT_PATH)
    $statusCapture = Invoke-Adb -Argv @('-s', $serialForDevice, 'exec-out', 'cat', $STATUS_PATH)
    $disabledCapture = Invoke-Adb -Argv @('-s', $serialForDevice, 'shell', 'if [ -e ' + $DISABLED_PATH + ' ]; then printf 1; else printf 0; fi')
    $loaderState = 'not read'
    if ($statusCapture.ExitCode -eq 0) {
        $stateText = (Get-CaptureText -Capture $statusCapture).Trim()
        switch ($stateText) {
            'safe'          { $loaderState = 'safe' }
            'active'        { $loaderState = 'active' }
            'healthy'       { $loaderState = 'healthy' }
            'healthy-alive' { $loaderState = 'healthy-alive' }
            'error'         { $loaderState = 'failed' }
            default         { $loaderState = 'unrecognised [' + $stateText + ']' }
        }
    }
    else {
        $loaderState = 'absent/unreadable'
    }
    $disabledState = 'unknown'
    if ($disabledCapture.ExitCode -eq 0) {
        $d = (Get-CaptureText -Capture $disabledCapture).Trim()
        if ($d -eq '1') { $disabledState = 'present (safe mode armed)' }
        elseif ($d -eq '0') { $disabledState = 'absent' }
    }
    $bootErr = $bootCapture.Stderr.Trim()
    if ($bootCapture.ExitCode -ne 0) {
        if ($bootErr -match 'No such file|not found' -and $bootErr -notmatch 'device .* not found') {
            # Absent counter, three ways. The old branch called all of them PASS on the
            # grounds that the host zeroes but never creates the file. That reasoning only
            # holds while there is nothing on disk to do the incrementing: the loader's
            # write_bootcount runs after natartos_init is entered, so a loader that fails
            # earlier leaves no counter and no pending evidence at all - the state
            # BRICK-PATH-HUNT.md Y09 names ("an absent counter is mistaken for a completed
            # boot"). An absent counter therefore refuses unless the loader is absent too.
            if ($null -eq $loaderOnDisk) {
                Add-Row -Id 6 -Check 'Bootcount / last install' -Result 'UNKNOWN' `
                    -Observed ('counter absent, but the tree could not be listed, so whether a loader exists to have incremented it is unknown. ' + $treeRaw.Trim()) `
                    -DeviceCommand $bootDeviceCommand `
                    -Note 'absence is not evidence of a completed boot (BRICK-PATH-HUNT.md Y09); refusing rather than guessing'
            }
            elseif ($loaderOnDisk) {
                Add-Row -Id 6 -Check 'Bootcount / last install' -Result 'UNKNOWN' `
                    -Observed ('counter absent while ' + $LOADER_PATH + ' is on disk: the launcher can fail before natartos_init reaches write_bootcount, which leaves no counter and no pending evidence. loader_status=' + $loaderState + '; disabled=' + $disabledState) `
                    -DeviceCommand $bootDeviceCommand `
                    -Note 'BRICK-PATH-HUNT.md Y09: record a durable pending trial before stopping stock; until then a missing counter cannot be read as a finished boot'
            }
            else {
                Add-Row -Id 6 -Check 'Bootcount / last install' -Result 'PASS' `
                    -Observed ('counter absent and no loader on disk, so nothing on this device can have incremented it (write_bootcount lives in ' + $LOADER_PATH + '); loader_status=' + $loaderState + '; disabled=' + $disabledState) `
                    -DeviceCommand $bootDeviceCommand
            }
        }
        else {
            Add-Row -Id 6 -Check 'Bootcount / last install' -Result 'UNKNOWN' `
                -Observed ('counter unreadable: ' + $bootErr) -DeviceCommand $bootDeviceCommand
        }
    }
    elseif ($bootCapture.Bytes.Length -ne 4) {
        Add-Row -Id 6 -Check 'Bootcount / last install' -Result 'UNKNOWN' `
            -Observed ('counter is ' + $bootCapture.Bytes.Length + ' bytes, not 4 - torn or truncated (BRICK-RISK.md:141); protocol::bootcount_pending -> None (protocol.rs:262); loader_status=' + $loaderState) `
            -DeviceCommand $bootDeviceCommand
    }
    else {
        $counter = [System.BitConverter]::ToUInt32($bootCapture.Bytes, 0)
        if ($counter -eq 0) {
            Add-Row -Id 6 -Check 'Bootcount / last install' -Result 'PASS' `
                -Observed ('counter=0 (launch survived >=30 s); loader_status=' + $loaderState + '; disabled=' + $disabledState) `
                -DeviceCommand $bootDeviceCommand
        }
        else {
            $extra = 'a launch did not reach the 30 s clear, so a start was left incomplete'
            if ($counter -ge $SAFE_THRESHOLD) { $extra = 'counter >= ' + $SAFE_THRESHOLD + ': the loader will write status "safe" and load no mods at the next start (STARTUP-MAP.md:21)' }
            Add-Row -Id 6 -Check 'Bootcount / last install' -Result 'FAIL' `
                -Observed ('counter=' + $counter + ' - ' + $extra + '; loader_status=' + $loaderState + '; disabled=' + $disabledState) `
                -DeviceCommand $bootDeviceCommand -Note 'clear with a confirmed recover (device.rs:180-188) before writing'
        }
    }
}

# ---------------------------------------------------------------------------------
# 7. Not already half-installed, and the bytes are the ones the manifest names
# ---------------------------------------------------------------------------------
# The listing itself is taken once, above row 6, because row 6 needs $loaderOnDisk to
# classify an absent counter. This row only grades what that observation returned.
#
# This row has two halves, and the first needs no headset. Every artefact the bundled
# manifest names must exist at the bundled path and hash to the digest the manifest
# declares. PREFLIGHT-AUDIT.md:55 names the gap that closes: "loader+manifest+inject.sh all
# present is PASS without checking manifest content or hashes, so a complete-but-stale or
# corrupt tree passes". A manifest that disagrees with its own bytes is FAIL whatever the
# device says, because those bytes are what an install pushes and what a manual recovery
# pushes back (BRICK-PATH-HUNT.md Y13 and B04).
$bundlePath = if ($Bundle) { $Bundle } else { $BUNDLE_DEFAULT }
$bundleSummary = 'bundle not read'
$bundleResult = 'UNKNOWN'
try {
    $manifestDoc = [IO.File]::ReadAllText((Join-Path -Path $bundlePath -ChildPath 'manifest.json')) | ConvertFrom-Json
    # The loader is a top-level member; everything else lives in files[] and mods[]. All
    # three are graded, because the manifest is one claim and a digest nobody checks is
    # not a digest.
    $declared = New-Object System.Collections.ArrayList
    if ($manifestDoc.loader) { $null = $declared.Add($manifestDoc.loader) }
    foreach ($f in @($manifestDoc.files)) { if ($f) { $null = $declared.Add($f) } }
    foreach ($f in @($manifestDoc.mods)) { if ($f) { $null = $declared.Add($f) } }
    $bundleProblems = New-Object System.Collections.ArrayList
    $bundleMatched = 0
    foreach ($entry in $declared) {
        $entryName = [string]$entry.file
        $wantHash = ([string]$entry.sha256).ToLowerInvariant()
        $entryPath = Join-Path -Path $bundlePath -ChildPath $entryName
        if (-not (Test-Path -LiteralPath $entryPath -PathType Leaf)) {
            $null = $bundleProblems.Add($entryName + ' absent')
            continue
        }
        if ($wantHash -notmatch '^[0-9a-f]{64}$') {
            $null = $bundleProblems.Add($entryName + ' declares no usable sha256')
            continue
        }
        $haveHash = (Get-FileHash -LiteralPath $entryPath -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($haveHash -ne $wantHash) {
            $null = $bundleProblems.Add($entryName + ' ' + $haveHash.Substring(0, 12) + ' != declared ' + $wantHash.Substring(0, 12))
        }
        else { $bundleMatched++ }
    }
    if ($declared.Count -eq 0) {
        $bundleResult = 'UNKNOWN'
        $bundleSummary = 'manifest names no artefacts'
    }
    elseif ($bundleProblems.Count -gt 0) {
        $bundleResult = 'FAIL'
        $bundleSummary = ($bundleProblems -join '; ')
    }
    else {
        $bundleResult = 'PASS'
        $bundleSummary = ('' + $bundleMatched + ' artefacts match their declared sha256')
    }
}
catch {
    $bundleResult = 'UNKNOWN'
    $bundleSummary = 'manifest unreadable at ' + $bundlePath + ': ' + $_.Exception.Message
}

if (-not $treeObserved) {
    if ($bundleResult -eq 'FAIL') {
        Add-Row -Id 7 -Check 'Not half-installed / boot bytes' -Result 'FAIL' `
            -Observed $bundleSummary -DeviceCommand $treeDeviceCommand `
            -Note 'the bundled bytes are what an install or a manual recovery would push; refusing before any write'
    }
    elseif ($null -eq $serialForDevice) {
        Add-Row -Id 7 -Check 'Not half-installed / boot bytes' -Result 'UNKNOWN' `
            -Observed ('tree not listed; loader/manifest/manifest-absent state unknown (' + $ROOT_PATH + '); bundle: ' + $bundleSummary) `
            -DeviceCommand $treeDeviceCommand
    }
    else {
        Add-Row -Id 7 -Check 'Not half-installed / boot bytes' -Result 'UNKNOWN' `
            -Observed ('listing did not parse; raw=[' + $treeRaw.Trim() + '] stderr=' + $treeStderr + '; bundle: ' + $bundleSummary) `
            -DeviceCommand $treeDeviceCommand
    }
}
else {
    $hasLoader = ($treeFlags[$LOADER_PATH] -eq '1')
    $hasManifest = ($treeFlags[$MANIFEST_PATH] -eq '1')
    $hasInject = ($false)
    if ($treeFlags.ContainsKey($INJECT_PATH)) { $hasInject = ($treeFlags[$INJECT_PATH] -eq '1') }
    $state = 'loader=' + $treeFlags[$LOADER_PATH] + ' manifest=' + $treeFlags[$MANIFEST_PATH] + ' inject.sh=' + $(if ($hasInject) { '1' } else { '0' }) + ' entries=' + $treeEntries + '; bundle: ' + $bundleSummary
    $result7 = 'UNKNOWN'
    $note7 = ''
    if ($hasLoader -and $hasManifest -and $hasInject) {
        $result7 = 'PASS'
    }
    elseif ($hasLoader -and -not $hasManifest) {
        $result7 = 'FAIL'
        $note7 = 'reference loop interrupted before manifest.json, which is written last (device.rs:153-154)'
    }
    elseif ($hasManifest -and -not $hasLoader) {
        $result7 = 'FAIL'
        $note7 = 'manifest without its loader - the tree cannot be started (package.rs:128)'
    }
    elseif ($hasLoader -and $hasManifest -and -not $hasInject) {
        $result7 = 'FAIL'
        $note7 = 'inject.sh missing although loader and manifest are present; start() requires it (device.rs:134)'
    }
    elseif (-not $hasLoader -and -not $hasManifest) {
        if ($treeEntries -eq 0) { $result7 = 'PASS' }
        else {
            $result7 = 'FAIL'
            $note7 = 'platform directory holds ' + $treeEntries + ' entries but no manifest - a partially deleted tree (BRICK-RISK.md:142)'
        }
    }
    # A coherent-looking installed tree does not clear this row while the bytes it would be
    # repaired from are not the bytes the manifest names, so the bundle verdict can only
    # ever lower the result here, never raise it.
    if ($bundleResult -eq 'FAIL') {
        $result7 = 'FAIL'
        $note7 = 'bundled bytes disagree with the manifest: ' + $bundleSummary
    }
    Add-Row -Id 7 -Check 'Not half-installed / boot bytes' -Result $result7 -Observed $state -DeviceCommand $treeDeviceCommand -Note $note7
}

# ---------------------------------------------------------------------------------
# 8. Free space, measured per mount, against the bytes this install actually needs
# ---------------------------------------------------------------------------------
# The requirement is not a policy number copied out of a document: it is the sum of the
# artefact sizes the manifest names, read off the tree the install pushes from, plus the
# headroom STORAGE-MAP.md:228 derives. The manifest is the source of truth; when its sum
# disagrees with the documented 2,535,475 B the row says so and uses the measured value.
$PAYLOAD_DOCUMENTED_BYTES = 2535475   # STORAGE-MAP.md:213, "full pushed tree (12 references)"
$BLOCK_ROUNDING_BYTES     = 49152     # STORAGE-MAP.md:228, "<=48 KiB across 12 files"

$payloadBytes  = $null
$payloadFiles  = 0
$payloadTrouble = ''
$manifestPath  = $null
$referenceRoot  = $null
# Three layouts, in the order they occur: this repo, the backend tree, and the shipped
# release (package-release.ps1 puts preflight.ps1 in tools\ and the payload in
# runtime\natartos-dist\, so the manifest travels with the script).
$referenceCandidates = @(
    '..\reference\goggles-backend\references\natartos-offline',
    '..\references\natartos-offline',
    '..\runtime\natartos-dist'
)
foreach ($candidate in $referenceCandidates) {
    $probe = Join-Path -Path $PSScriptRoot -ChildPath $candidate
    if (Test-Path -LiteralPath (Join-Path -Path $probe -ChildPath 'manifest.json') -PathType Leaf) {
        $referenceRoot = $probe
        $manifestPath = Join-Path -Path $probe -ChildPath 'manifest.json'
        break
    }
}
if ($null -eq $manifestPath) {
    $payloadTrouble = 'no manifest.json under any of: ' + (($referenceCandidates | ForEach-Object { $_ }) -join ', ')
}
else {
    # Normalised so the command column names a real file rather than scripts\..\reference,research\...
    $referenceRoot = [System.IO.Path]::GetFullPath($referenceRoot)
    $manifestPath = [System.IO.Path]::GetFullPath($manifestPath)
    try {
        $payloadDoc = Get-Content -LiteralPath $manifestPath -Raw -ErrorAction Stop | ConvertFrom-Json
        # The three lists device.rs:153 walks, in the order it walks them: loader, files, mods.
        $payloadEntries = @()
        if ($null -ne $payloadDoc.PSObject.Properties['loader']) { $payloadEntries += $payloadDoc.loader }
        foreach ($entry in @($payloadDoc.files)) { if ($null -ne $entry) { $payloadEntries += $entry } }
        foreach ($entry in @($payloadDoc.mods)) { if ($null -ne $entry) { $payloadEntries += $entry } }
        $sum = [int64]0
        $count = 0
        foreach ($entry in $payloadEntries) {
            $name = [string]$entry.file
            if ([string]::IsNullOrWhiteSpace($name)) { throw 'manifest entry without a "file" name' }
            $source = [System.IO.Path]::Combine($referenceRoot, $name)
            if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
                throw ('manifest names ' + $name + ', which is not on disk beside it at ' + $source)
            }
            $sum = $sum + (Get-Item -LiteralPath $source -ErrorAction Stop).Length
            $count = $count + 1
        }
        if ($count -eq 0) { throw 'manifest names no artefacts at all' }
        $payloadBytes = $sum
        $payloadFiles = $count
    }
    catch {
        $payloadBytes = $null
        $payloadTrouble = $_.Exception.Message
    }
}

# Required = payload + headroom, where the headroom is the payload again plus the ext4 block
# rounding: install() (device.rs:147-160) has no rollback, so a one-block margin is not a
# margin (STORAGE-MAP.md:228). The documented 8 MiB floor still governs when it is larger.
$requiredBytes = $null
$requiredKb = $null
$payloadRequirementKb = $null
$requiredInodes = $null
if ($null -ne $payloadBytes) {
    $headroomBytes = $payloadBytes + $BLOCK_ROUNDING_BYTES
    $requiredBytes = $payloadBytes + $headroomBytes
    $payloadRequirementKb = [int64][Math]::Ceiling([double]$requiredBytes / 1024.0)
    $requiredKb = $payloadRequirementKb
    if ($requiredKb -lt $FLOOR_VENDOR_KB) { $requiredKb = $FLOOR_VENDOR_KB }
    # File records, not bytes. write_file stages "<parent>/.gogglesctl-<unique>" beside the
    # destination and renames (device.rs:55-60), so the tree costs one inode per artefact and
    # a torn install costs a second one for the temp that outlives it. Doubling mirrors the
    # byte rule and adds the marker, status and probe files to the same budget.
    $requiredInodes = (2 * $payloadFiles) + $INODE_SLACK
}

# STORAGE-MAP.md:25, changed in two respects. One df per path, with the asked-about path
# carried into the line: multi-argument df prints the mount point but not which argument it
# answered for, so a shared filesystem (df -k /vendor answering mount=/data) could not be
# paired with its path at all. And a second df -i pass over the same paths, because a mount
# can hold free blocks with no free file records and fail the write identically
# (BRICK-PATH-HUNT.md Y02, docs/INSTALL-ORDERING.md:33).
$mountScript = @'
for p in /vendor/natartos /vendor /data /data/local/tmp /blackbox; do df -k "$p" 2>/dev/null | awk -v p="$p" 'NR>1{printf "path=%s total_kb=%s avail_kb=%s fs=%s mount=%s\n",p,$2,$4,$1,$6}'; done
for p in /vendor/natartos /vendor /data /data/local/tmp /blackbox; do df -i "$p" 2>/dev/null | awk -v p="$p" 'NR>1{printf "inodepath=%s total_inodes=%s free_inodes=%s fs=%s mount=%s\n",p,$2,$4,$1,$6}'; done
true
'@
$mountScript = $mountScript.Trim()
$mountDeviceCommand = 'adb -s <serial> shell "' + (New-CheckedScript -Script $mountScript) + '"'

$mountRows = @()
$inodeRows = @()
$vendorMountRow = $null
$dataMountRow = $null
$blackboxMountRow = $null
$vendorInodeRow = $null

$payloadText = if ($null -eq $payloadBytes) { 'payload unknown (' + $payloadTrouble + ')' }
               else { 'payload=' + $payloadBytes + ' B over ' + $payloadFiles + ' artefacts' }
$requirementText = if ($null -eq $requiredKb) { 'required=unknown' }
                   elseif ($requiredKb -eq $payloadRequirementKb) { 'required=' + $requiredKb + ' KiB = payload + 100% margin + ' + $BLOCK_ROUNDING_BYTES + ' B block rounding (STORAGE-MAP.md:228)' }
                   else { 'required=' + $requiredKb + ' KiB = the larger of ' + $payloadRequirementKb + ' KiB (payload + 100% margin + ' + $BLOCK_ROUNDING_BYTES + ' B block rounding, STORAGE-MAP.md:228) and the ' + $FLOOR_VENDOR_KB + ' KiB documented platform floor' }

if ($SkipSpace) {
    $msg = 'Space check waived by -SkipSpace. ENOSPC mid-write risk (STORAGE-MAP.md:7) is NOT covered by this run.'
    $null = $script:Warnings.Add($msg)
    Add-Row -Id 8 -Check 'Free space per mount' -Result 'SKIP' -Observed ('WAIVED by -SkipSpace; ' + $payloadText + '; ' + $requirementText + '; avail_kb and free_inodes not measured') `
        -Command ('manifest: ' + $(if ($null -eq $manifestPath) { '(not found)' } else { $manifestPath })) `
        -DeviceCommand $mountDeviceCommand -Note 'waived at operator request; neither the block budget nor the file-record budget is proven'
}
elseif ($null -eq $serialForDevice) {
    Add-Row -Id 8 -Check 'Free space per mount' -Result 'UNKNOWN' `
        -Observed ('no device serial; avail_kb not measured; ' + $payloadText + '; ' + $requirementText + '; the mount holding /vendor/natartos and the mount holding /data are both unidentified') `
        -Command ('manifest: ' + $(if ($null -eq $manifestPath) { '(not found)' } else { $manifestPath })) `
        -DeviceCommand $mountDeviceCommand
}
else {
    $mountProbe = Invoke-CheckedShell -Serial $serialForDevice -Script $mountScript
    if ($mountProbe.Marker -and $mountProbe.DeviceExit -eq '0') {
        foreach ($line in ($mountProbe.Body -split "`r?`n")) {
            # Anchored: the inode pass prints its own "inodepath=" prefix, and an unanchored
            # "path=" would find that substring too.
            if ($line -match '^\s*path=(\S+)\s+total_kb=(\d+)\s+avail_kb=(\d+)\s+fs=(\S+)\s+mount=(\S+)') {
                $mountRows += [pscustomobject]@{
                    path  = $matches[1]
                    total = [int64]$matches[2]
                    avail = [int64]$matches[3]
                    fs    = $matches[4]
                    mount = $matches[5]
                }
            }
            elseif ($line -match '^\s*inodepath=(\S+)\s+total_inodes=(\d+)\s+free_inodes=(\d+)\s+fs=(\S+)\s+mount=(\S+)') {
                $inodeRows += [pscustomobject]@{
                    path  = $matches[1]
                    total = [int64]$matches[2]
                    free  = [int64]$matches[3]
                    fs    = $matches[4]
                    mount = $matches[5]
                }
            }
        }
    }
    if ($mountRows.Count -eq 0) {
        Add-Row -Id 8 -Check 'Free space per mount' -Result 'UNKNOWN' `
            -Observed ('df returned no parseable rows, so neither mount can be identified; ' + $payloadText + '; ' + $requirementText + '; raw=[' + $mountProbe.Body + '] stderr=' + $mountProbe.Stderr) `
            -Command ('manifest: ' + $(if ($null -eq $manifestPath) { '(not found)' } else { $manifestPath })) `
            -DeviceCommand $mountDeviceCommand `
            -Note 'multi-argument df is UNKNOWN on this unit (STORAGE-MAP.md:35); a rejection surfaces here as UNKNOWN, never as PASS'
    }
    else {
        $vendorMountRow = Resolve-MountForPath -Rows $mountRows -Path $ROOT_PATH
        $dataMountRow = Resolve-MountForPath -Rows $mountRows -Path '/data'
        $blackboxMountRow = Resolve-MountForPath -Rows $mountRows -Path '/blackbox'
        $vendorInodeRow = Resolve-MountForPath -Rows $inodeRows -Path $ROOT_PATH

        $result8 = 'UNKNOWN'
        $notes8 = New-Object System.Collections.ArrayList
        $observed8 = @($payloadText, $requirementText)

        if ($null -eq $vendorMountRow) {
            $null = $notes8.Add('the mount holding ' + $ROOT_PATH + ' could not be identified from df output; the required bytes cannot be compared against anything')
        }
        else {
            $observed8 += ($ROOT_PATH + ' mount=' + $vendorMountRow.mount + ' avail_kb=' + $vendorMountRow.avail + ' need_kb=' + $requiredKb)
        }
        if ($null -eq $dataMountRow) {
            $null = $notes8.Add('the mount holding /data could not be identified from df output')
        }
        else {
            $observed8 += ('/data mount=' + $dataMountRow.mount + ' avail_kb=' + $dataMountRow.avail)
        }

        if ($null -eq $payloadBytes) {
            $null = $notes8.Add('the required bytes are unknown, so no amount of free space can be called sufficient')
        }
        elseif ($null -ne $vendorMountRow -and $null -ne $dataMountRow) {
            if ($vendorMountRow.mount -eq $dataMountRow.mount) {
                $observed8 += ('/vendor/natartos and /data share ' + $vendorMountRow.mount + ': the runtime consumers below compete with the install for the same blocks (STORAGE-MAP.md:38-40)')
            }
            else {
                $observed8 += ('/data is a separate mount from ' + $vendorMountRow.mount + ': only the ' + $vendorMountRow.mount + ' figure gates the install')
            }
            if ($vendorMountRow.avail -lt $requiredKb) {
                $result8 = 'FAIL'
                $null = $notes8.Add($ROOT_PATH + ': avail_kb=' + $vendorMountRow.avail + ' is short of the ' + $requiredKb + ' KiB this install needs by ' + ($requiredKb - $vendorMountRow.avail) + ' KiB; install() has no rollback (device.rs:147-160)')
            }
            else {
                $result8 = 'PASS'
            }
        }

        if ($null -ne $blackboxMountRow) {
            $blackboxNote = '/blackbox mount=' + $blackboxMountRow.mount + ' avail_kb=' + $blackboxMountRow.avail
            if ($null -ne $vendorMountRow -and $blackboxMountRow.mount -eq $vendorMountRow.mount) {
                $blackboxNote = $blackboxNote + ' (same filesystem as the install: clearing flight logs does free blocks the install needs)'
            }
            elseif ($null -ne $vendorMountRow) {
                $blackboxNote = $blackboxNote + ' (separate filesystem: clearing flight logs frees nothing the install needs, STORAGE-MAP.md:43-44)'
            }
            $observed8 += $blackboxNote
        }
        else {
            $null = $notes8.Add('/blackbox did not appear in df output; whether clearing logs could help the install is unknown (STORAGE-MAP.md:41-44)')
        }
        # File records, BRICK-PATH-HUNT.md Y02. A mount with free blocks and no free inodes
        # fails the same write, and it fails mid-reference-loop with earlier renames already
        # committed. This runs after the byte verdict so it can only tighten it: PASS needs
        # both budgets proven, and an unmeasured inode count is UNKNOWN, never sufficient.
        if ($null -eq $requiredInodes) {
            if ($result8 -eq 'PASS') { $result8 = 'UNKNOWN' }
            $null = $notes8.Add('the file-record requirement is unknown because the artefact count is unknown, so inode exhaustion cannot be excluded (BRICK-PATH-HUNT.md Y02)')
        }
        elseif ($null -eq $vendorInodeRow) {
            if ($result8 -eq 'PASS') { $result8 = 'UNKNOWN' }
            $null = $notes8.Add('free inodes on the mount holding ' + $ROOT_PATH + ' were not measurable - df -i returned no parseable row - so a write that fails on file records cannot be excluded; unmeasured is not sufficient (BRICK-PATH-HUNT.md Y02)')
        }
        else {
            $observed8 += ('free_inodes=' + $vendorInodeRow.free + ' need_inodes=' + $requiredInodes + ' on mount=' + $vendorInodeRow.mount)
            if ($vendorInodeRow.free -lt $requiredInodes) {
                $result8 = 'FAIL'
                $null = $notes8.Add($ROOT_PATH + ': free inodes=' + $vendorInodeRow.free + ' against the ' + $requiredInodes + ' file records the reference loop needs, short by ' + ($requiredInodes - $vendorInodeRow.free) + '; install() has no rollback (device.rs:147-160)')
            }
        }
        if ($null -ne $payloadBytes -and $payloadBytes -ne $PAYLOAD_DOCUMENTED_BYTES) {
            $null = $notes8.Add('measured payload ' + $payloadBytes + ' B disagrees with the documented ' + $PAYLOAD_DOCUMENTED_BYTES + ' B (STORAGE-MAP.md:213); the measured figure is the one compared')
        }

        Add-Row -Id 8 -Check 'Free space per mount' -Result $result8 -Observed ($observed8 -join '; ') `
            -Command ('manifest: ' + $(if ($null -eq $manifestPath) { '(not found)' } else { $manifestPath })) `
            -DeviceCommand $mountDeviceCommand -Note (($notes8 | ForEach-Object { $_ }) -join '; ')
    }
}

# ---------------------------------------------------------------------------------
# 9. Verify the previously active flight closed across a reboot.
# ---------------------------------------------------------------------------------
Add-Row -Id 9 -Check 'Flight log provably closed' -Result $flightClosure.Result `
    -Observed $flightClosure.Observed -DeviceCommand $flightEvidenceCommand

# ---------------------------------------------------------------------------------
# Rendering
# ---------------------------------------------------------------------------------
function Split-Cell {
    param([string]$Text,[int]$Width)
    $lines = New-Object System.Collections.ArrayList
    $words = @()
    foreach ($w in ($Text -split '\s+')) { if ($w -ne '') { $words += $w } }
    if ($words.Count -eq 0) { $null = $lines.Add(''); return $lines }
    $current = ''
    foreach ($w in $words) {
        while ($w.Length -gt $Width) {
            if ($current -ne '') { $null = $lines.Add($current); $current = '' }
            $null = $lines.Add($w.Substring(0, $Width))
            $w = $w.Substring($Width)
        }
        if ($current -eq '') { $current = $w }
        elseif (($current.Length + 1 + $w.Length) -le $Width) { $current = $current + ' ' + $w }
        else { $null = $lines.Add($current); $current = $w }
    }
    if ($current -ne '') { $null = $lines.Add($current) }
    return $lines
}

function Format-Row {
    param($Row,[int]$W1,[int]$W2,[int]$W3,[int]$W4)
    # @() forces an array: a one-line cell would otherwise come back as a bare string
    # and $c1[0] would index the string's first character.
    $c1 = @(Split-Cell -Text $Row.check -Width $W1)
    $c2 = @(Split-Cell -Text $Row.result -Width $W2)
    $c3 = @(Split-Cell -Text $Row.observed -Width $W3)
    $c4 = @(Split-Cell -Text (Format-CommandCell -Row $Row) -Width $W4)
    $height = [Math]::Max([Math]::Max($c1.Count, $c2.Count), [Math]::Max($c3.Count, $c4.Count))
    for ($i = 0; $i -lt $height; $i++) {
        $p1 = ''; $p2 = ''; $p3 = ''; $p4 = ''
        if ($i -lt $c1.Count) { $p1 = $c1[$i] }
        if ($i -lt $c2.Count) { $p2 = $c2[$i] }
        if ($i -lt $c3.Count) { $p3 = $c3[$i] }
        if ($i -lt $c4.Count) { $p4 = $c4[$i] }
        $out = $p1.PadRight($W1) + ' | ' + $p2.PadRight($W2) + ' | ' + $p3.PadRight($W3) + ' | ' + $p4
        Write-Output ($out.TrimEnd())
    }
}

$counts = @{ PASS = 0; FAIL = 0; UNKNOWN = 0; SKIP = 0 }
foreach ($r in $script:Rows) {
    if ($counts.ContainsKey($r.result)) { $counts[$r.result] = $counts[$r.result] + 1 }
}
$exitCode = 0
if ($counts['FAIL'] -gt 0 -or $counts['UNKNOWN'] -gt 0) { $exitCode = 1 }

$now = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
$hostName = $env:COMPUTERNAME

if ($Json) {
    $checks = @()
    foreach ($r in $script:Rows) {
        $checks += [pscustomobject]@{
            id             = $r.id
            check          = $r.check
            result         = $r.result
            observed       = $r.observed
            command        = $r.command
            device_command = $r.device_command
            device_command_verified = ($r.device_command -eq '')
            note           = $r.note
        }
    }
    $doc = [pscustomobject]@{
        schema        = 1
        generated_utc = $now
        host          = $hostName
        powershell    = $PSVersionTable.PSVersion.ToString()
        adb           = [pscustomobject]@{
            path    = $script:AdbPath
            version = $script:AdbVersion
            devices = @($adbSerials)
        }
        params        = [pscustomobject]@{
            json      = $true
            skip_space = [bool]$SkipSpace
            bundle    = $bundlePath
        }
        checks        = $checks
        summary       = [pscustomobject]@{
            pass       = $counts['PASS']
            fail       = $counts['FAIL']
            unknown    = $counts['UNKNOWN']
            skipped    = $counts['SKIP']
            exit_code  = $exitCode
        }
        warnings      = @($script:Warnings)
    }
    Write-Output ($doc | ConvertTo-Json -Depth 6)
}
else {
    Write-Output 'PREFLIGHT - checks that must pass before anything is written to the headset'
    Write-Output ('generated ' + $now + ' on ' + $hostName + '  PowerShell ' + $PSVersionTable.PSVersion.ToString())
    if ($null -eq $script:AdbPath) { Write-Output 'adb: not found on PATH' }
    else { Write-Output ('adb: ' + $script:AdbVersion + '  (' + $script:AdbPath + ')') }
    if ($adbSerials.Count -gt 0) { Write-Output ('attached: ' + ($adbSerials -join ', ')) }
    else { Write-Output 'attached: none' }
    Write-Output ''
    $w1 = 27; $w2 = 7; $w3 = 42; $w4 = 54
    $rule = ('-' * $w1) + '-+-' + ('-' * $w2) + '-+-' + ('-' * $w3) + '-+-' + ('-' * $w4)
    $header = [pscustomobject]@{
        check    = 'CHECK'
        result   = 'RESULT'
        observed = 'OBSERVED VALUE'
        command  = 'COMMAND USED'
    }
    Format-Row -Row $header -W1 $w1 -W2 $w2 -W3 $w3 -W4 $w4
    Write-Output $rule
    foreach ($r in $script:Rows) {
        Format-Row -Row $r -W1 $w1 -W2 $w2 -W3 $w3 -W4 $w4
        if ($r.note -ne '') { Write-Output ('NOTE: ' + $r.note) }
        Write-Output $rule
    }
    Write-Output ''
    foreach ($wmsg in $script:Warnings) { Write-Output ('WARNING: ' + $wmsg) }
    if ($script:Warnings.Count -gt 0) { Write-Output '' }
    Write-Output ('SUMMARY: ' + $counts['PASS'] + ' PASS, ' + $counts['FAIL'] + ' FAIL, ' + $counts['UNKNOWN'] + ' UNKNOWN, ' + $counts['SKIP'] + ' SKIPPED -> exit ' + $exitCode)
    if ($exitCode -ne 0) {
        Write-Output 'GATE CLOSED: one or more checks are FAIL or UNKNOWN. Do not write to the headset.'
    }
    else {
        Write-Output 'GATE OPEN: every check that was evaluated passed.'
    }
    Write-Output ('exit code: ' + $exitCode)
}

exit $exitCode
