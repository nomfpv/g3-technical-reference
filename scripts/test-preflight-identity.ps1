<#
.SYNOPSIS
    Proves the identity gate in scripts/preflight.ps1: only the physical USB parent of the
    named DJI VID/PID, whose iSerial matches the sole adb serial ignoring case, may be
    addressed. Every other state must emit all nine rows and send no shell or exec-out.

.DESCRIPTION
    Three seams, all local, none touching a headset:

      - preflight.ps1 -PnpFixture <json>  replaces Get-PnpDevice with a document of PnP
        instance ids. It short-circuits discovery only; the adb half still has to agree.
      - a compiled stub named adb.exe, placed first on PATH, that answers `version` and
        `devices` from environment variables and appends every argv it was handed to a log
        file. The log is the evidence: one line per invocation, fields separated by US
        (0x1F), so "was a shell or exec-out ever sent" is a field comparison rather than a
        substring guess.
      - a disposable LOCALAPPDATA per case, so %LOCALAPPDATA%\g3workbench\preflight\
        flight-baseline.json is written by the test rather than read from this machine.
        The stub answers the fixed flight shell in preflight-flight.ps1 from a synthetic
        body file, which is what makes rows 5 and 9 reachable with no device attached.

    Rows 5 and 9 share one observation and one comparison (Get-FlightClosure), so they are
    asserted as a pair: both rows, the same verdict, and PASS only when a different kernel
    boot id is corroborated by a retired index or a vanished marker. The five refusing
    states - no baseline, foreign baseline, one boot, unreadable read, unreadable baseline -
    and the refuted state are all driven from files this script writes.

    Builds the stub with Add-Type -OutputAssembly (in-box compiler, offline). Nothing here
    writes to the headset, reboots, unlocks, or opens USB directly.

.PARAMETER KeepTemp
    Leave the compiled stub, the fixtures and the argv logs on disk for inspection.

.EXAMPLE
    powershell -NoProfile -File scripts/test-preflight-identity.ps1
#>
[CmdletBinding()]
param(
    [switch]$KeepTemp
)

$ErrorActionPreference = 'Stop'

$PreflightPath = Join-Path -Path $PSScriptRoot -ChildPath 'preflight.ps1'
$SelfPath      = $PSCommandPath
$Us            = [string][char]31           # field separator in the argv log
$VidPid        = 'VID_2CA3&PID_0020'
$ParentIds     = @(
    'USB\' + $VidPid + '\G3TEST000001'
)
$MiIds         = @(
    'USB\' + $VidPid + '&MI_00\6&1A2B3C4D&0&0000',
    'USB\' + $VidPid + '&MI_01\6&1A2B3C4D&0&0001'
)

# Flight baselines. preflight.ps1 reads its saved observation from
# %LOCALAPPDATA%\g3workbench\preflight\flight-baseline.json, so every case gets its own
# disposable LOCALAPPDATA rather than the host profile: the seam has to be exercised
# without ever reading or writing the machine's own baseline.
$BaselineRelative = 'g3workbench\preflight\flight-baseline.json'
$BootOld          = 'b0000000-0000-4000-8000-000000000001'
$BootNew          = 'b0000000-0000-4000-8000-000000000002'
$FlightSerial     = 'G3TEST000001'
$ForeignSerial    = '9ZZZUNRELATED'

$script:Failures = 0
$script:Checks   = 0

function Assert-That {
    param(
        [string]$Case,
        [string]$What,
        [bool]$Passed,
        [string]$Evidence = ''
    )
    $script:Checks = $script:Checks + 1
    if ($Passed) {
        Write-Output ('  ok   ' + $What)
    }
    else {
        $script:Failures = $script:Failures + 1
        $suffix = if ($Evidence -ne '') { '  [' + $Evidence + ']' } else { '' }
        Write-Output ('  FAIL ' + $What + $suffix)
    }
}

# ---------------------------------------------------------------------------------
# Parser check - a script that compiles is the first thing this file can prove
# ---------------------------------------------------------------------------------
function Test-Parses {
    param([string]$Path, [string]$What)
    $errors = $null
    $tokens = $null
    $null = [System.Management.Automation.Language.Parser]::ParseFile($Path, [ref]$tokens, [ref]$errors)
    $first = ''
    if ($null -ne $errors -and $errors.Count -gt 0) {
        $first = $errors[0].Extent.StartLineNumber.ToString() + ': ' + $errors[0].Message
    }
    Assert-That -Case 'parser' -What ($What + ' parses') -Passed ($null -eq $errors -or $errors.Count -eq 0) -Evidence $first
}

# ---------------------------------------------------------------------------------
# The stub adb
# ---------------------------------------------------------------------------------
$StubSource = @'
using System;
using System.IO;

public class FakeAdb
{
    public static int Main(string[] args)
    {
        string logPath = Environment.GetEnvironmentVariable("g3workbench_FAKE_ADB_LOG");
        if (!string.IsNullOrEmpty(logPath))
        {
            string line = string.Join(((char)31).ToString(), args);
            File.AppendAllText(logPath, line + "\n");
        }

        // The flight observation script is recognised by the terminator it prints, and it is
        // the only command answered from a file: one synthetic device-side body per case, so
        // row 5 and row 9 can be driven without a headset. Everything else stays silent.
        foreach (string a in args)
        {
            if (a != null && a.IndexOf("FLIGHT_END=1", StringComparison.Ordinal) >= 0)
            {
                string bodyPath = Environment.GetEnvironmentVariable("g3workbench_FAKE_ADB_FLIGHT_FILE");
                string body = string.Empty;
                if (!string.IsNullOrEmpty(bodyPath) && File.Exists(bodyPath))
                {
                    body = File.ReadAllText(bodyPath).TrimEnd('\r', '\n');
                }
                Console.Out.Write(body + "\n__GOGGLESCTL_EXIT=0\n");
                return 0;
            }
        }

        string first = args.Length > 0 ? args[0] : string.Empty;
        if (first == "version")
        {
            Console.Out.Write("Android Debug Bridge version 1.0.41\nVersion 37.0.2-g3workbench-stub\n");
        }
        else if (first == "devices")
        {
            Console.Out.Write("List of devices attached\n");
            string devices = Environment.GetEnvironmentVariable("g3workbench_FAKE_ADB_DEVICES");
            if (!string.IsNullOrEmpty(devices))
            {
                foreach (string entry in devices.Split(';'))
                {
                    string trimmed = entry.Trim();
                    if (trimmed.Length > 0) { Console.Out.Write(trimmed + "\tdevice\n"); }
                }
            }
            Console.Out.Write("\n");
        }

        return 0;
    }
}
'@

function New-FakeAdb {
    param([string]$Directory)
    $exe = Join-Path -Path $Directory -ChildPath 'adb.exe'
    Add-Type -TypeDefinition $StubSource -OutputAssembly $exe -OutputType ConsoleApplication
    if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) {
        throw ('the adb stub was not produced at ' + $exe)
    }
    return $exe
}

# ---------------------------------------------------------------------------------
# The argv log the stub appends: one line per invocation, US-separated fields
# ---------------------------------------------------------------------------------
function Read-ArgvLog {
    param([string]$Path)
    $invocations = @()
    if (Test-Path -LiteralPath $Path) {
        foreach ($line in (Get-Content -LiteralPath $Path)) {
            if ($line.Trim() -eq '') { continue }
            $invocations += , ($line -split [regex]::Escape($Us))
        }
    }
    $deviceCalls = @()
    foreach ($fields in $invocations) {
        if ($fields.Count -ge 3 -and (@('shell', 'exec-out') -contains $fields[2])) {
            $deviceCalls += , $fields
        }
    }
    return [pscustomobject]@{
        Invocations = $invocations
        DeviceCalls = $deviceCalls
    }
}

# A synthetic device-side body for the fixed flight shell in preflight-flight.ps1. The
# lines are what that script prints, and nothing else: ConvertFrom-FlightObservation
# rejects any line it did not write.
function New-FlightBody {
    param(
        [string]$BootId,
        [string]$Index,
        [string[]]$Markers = @(),
        [string]$Listing = 'OK'
    )
    $lines = @()
    $lines += ('FLIGHT_BOOT_ID=' + $BootId)
    $lines += ('FLIGHT_INDEX=' + $Index)
    $lines += ('FLIGHT_LIST=' + $Listing)
    foreach ($m in $Markers) { $lines += ('FLIGHT_MARKER=' + $m) }
    $lines += 'FLIGHT_END=1'
    return ($lines -join "`n")
}

function New-BaselineObject {
    param(
        [string]$Serial,
        [string]$BootId,
        [string]$Index,
        [string[]]$Markers
    )
    return [pscustomobject]@{
        Serial  = $Serial
        BootId  = $BootId
        Index   = $Index
        Markers = @($Markers)
    }
}

# ---------------------------------------------------------------------------------
# One case: fixture in, nine rows and an argv log out
# ---------------------------------------------------------------------------------
function Invoke-Case {
    param(
        [string]$Name,
        [string[]]$InstanceIds,
        [string]$AdbDevices,
        [string]$Directory,
        [string]$FlightBody = '',
        [object]$Baseline = $null,
        [string]$BaselineText = ''
    )
    $fixture = Join-Path -Path $Directory -ChildPath ('pnp-' + $Name + '.json')
    $log     = Join-Path -Path $Directory -ChildPath ('argv-' + $Name + '.log')
    $ids     = @()
    foreach ($i in $InstanceIds) { $ids += $i }
    ConvertTo-Json -InputObject @($ids) -Depth 3 | Set-Content -LiteralPath $fixture -Encoding ASCII
    if (Test-Path -LiteralPath $log) { Remove-Item -LiteralPath $log -Force }

    # A disposable profile per case. Nothing here reads or writes the host's own
    # flight baseline, so a stale one on this workstation cannot colour a verdict.
    $profileRoot  = Join-Path -Path $Directory -ChildPath ('localappdata-' + $Name)
    $baselinePath = Join-Path -Path $profileRoot -ChildPath $BaselineRelative
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $baselinePath) -Force
    if ($BaselineText -ne '') {
        Set-Content -LiteralPath $baselinePath -Value $BaselineText -Encoding ASCII
    }
    elseif ($null -ne $Baseline) {
        ConvertTo-Json -InputObject $Baseline -Depth 4 -Compress | Set-Content -LiteralPath $baselinePath -Encoding ASCII
    }

    $flightPath = Join-Path -Path $Directory -ChildPath ('flight-' + $Name + '.body')
    if ($FlightBody -ne '') { Set-Content -LiteralPath $flightPath -Value $FlightBody -Encoding ASCII }

    $env:g3workbench_FAKE_ADB_LOG = $log
    $env:g3workbench_FAKE_ADB_DEVICES = $AdbDevices
    $env:g3workbench_FAKE_ADB_FLIGHT_FILE = $flightPath
    $env:LOCALAPPDATA = $profileRoot

    $raw = @(& powershell -NoProfile -ExecutionPolicy Bypass -File $PreflightPath -Json -PnpFixture $fixture 2>$null)
    $exitCode = $LASTEXITCODE
    $text = ($raw -join "`n")

    # A -PnpFixture run warns, and this host writes warnings to the same stdout handle the
    # document arrives on, so the document is cut out by its outermost braces.
    $doc = $null
    $open = $text.IndexOf('{')
    $close = $text.LastIndexOf('}')
    if ($open -ge 0 -and $close -gt $open) {
        try { $doc = $text.Substring($open, $close - $open + 1) | ConvertFrom-Json } catch { $doc = $null }
    }

    $logged = Read-ArgvLog -Path $log

    return [pscustomobject]@{
        Name         = $Name
        Document     = $doc
        Text         = $text
        ExitCode     = $exitCode
        Invocations  = $logged.Invocations
        DeviceCalls  = $logged.DeviceCalls
        DeviceCalls0 = ($logged.DeviceCalls.Count -eq 0)
        BaselinePath = $baselinePath
    }
}

function Get-Row {
    param($Result, [int]$Id)
    if ($null -eq $Result.Document) { return $null }
    $hit = @($Result.Document.checks | Where-Object { [string]$_.id -eq [string]$Id } | Select-Object -First 1)
    if ($hit.Count -eq 1) { return $hit[0] }
    return $null
}

function Assert-NineRows {
    param($Result, [string]$Label)
    $count = 0
    if ($null -ne $Result.Document) { $count = @($Result.Document.checks).Count }
    Assert-That -Case $Result.Name -What ($Label + ': nine rows emitted') -Passed ($count -eq 9) -Evidence ('rows=' + $count)
    # The count alone is not the schema: ids, fields and result vocabulary are checked too,
    # so an extra row cannot hide a missing one and a renamed field cannot pass silently.
    Assert-NineRowSchema -Result $Result -Label $Label
}

function Get-RowSummary {
    param($Result)
    if ($null -eq $Result.Document) { return ('no JSON on stdout (exit ' + $Result.ExitCode + ')') }
    return ((@($Result.Document.checks) | ForEach-Object { [string]$_.id + '=' + [string]$_.result }) -join ' ')
}

# The contract every consumer of -Json depends on: nine rows, ids 1..9 each exactly once,
# every documented field present, and no result outside the four the gate defines.
function Assert-NineRowSchema {
    param($Result, [string]$Label)
    $rows = @()
    if ($null -ne $Result.Document) { $rows = @($Result.Document.checks) }
    $expected = @('1', '2', '3', '4', '5', '6', '7', '8', '9')
    $ids      = @($rows | ForEach-Object { [string]$_.id })
    $missing  = @($expected | Where-Object { $ids -notcontains $_ })
    $dupes    = @($ids | Group-Object | Where-Object { $_.Count -gt 1 } | ForEach-Object { $_.Name })
    $allowed  = @('PASS', 'FAIL', 'UNKNOWN', 'SKIP')
    $badOut   = @($rows | Where-Object { $allowed -notcontains [string]$_.result })
    $absentField = @()
    foreach ($r in $rows) {
        foreach ($f in @('id', 'check', 'result', 'observed', 'command', 'device_command', 'note')) {
            if ($null -eq $r.PSObject.Properties[$f]) { $absentField += ([string]$r.id + '/' + $f) }
        }
    }
    $ok = ($rows.Count -eq 9 -and $missing.Count -eq 0 -and $dupes.Count -eq 0 -and
           $badOut.Count -eq 0 -and $absentField.Count -eq 0)
    Assert-That -Case $Result.Name -What ($Label + ': schema is nine rows, ids 1..9 once each, fields and results intact') -Passed $ok `
        -Evidence ('rows=' + $rows.Count + ' missing=' + ($missing -join ',') + ' dupes=' + ($dupes -join ',') +
                   ' offSchema=' + $badOut.Count + ' absentFields=' + ($absentField -join ','))
}

# Rows 5 and 9 are two views of one observation: row 5 names the active log, row 9 carries
# the closure verdict and its evidence. They share $flightClosure in preflight.ps1, so a
# disagreement between them is itself a defect.
function Assert-FlightRows {
    param(
        $Result,
        [string]$Label,
        [string]$Expected,
        [string[]]$Evidence = @()
    )
    $r5 = Get-Row -Result $Result -Id 5
    $r9 = Get-Row -Result $Result -Id 9
    $got5 = if ($null -eq $r5) { 'absent' } else { [string]$r5.result }
    $got9 = if ($null -eq $r9) { 'absent' } else { [string]$r9.result }
    Assert-That -Case $Result.Name -What ($Label + ': rows 5 and 9 both ' + $Expected) `
        -Passed ($got5 -eq $Expected -and $got9 -eq $Expected) -Evidence ('row5=' + $got5 + ' row9=' + $got9)

    foreach ($needle in $Evidence) {
        $have = ($null -ne $r9 -and ([string]$r9.observed).Contains($needle))
        Assert-That -Case $Result.Name -What ($Label + ': row 9 evidence names "' + $needle + '"') -Passed $have `
            -Evidence ([string]$r9.observed)
    }
}

function Test-FlightScriptSent {
    param($Result)
    $sent = @($Result.Invocations | Where-Object { @($_ | Where-Object { $_ -like '*FLIGHT_END=1*' }) })
    return ($sent.Count -ge 1)
}

# -RecordFlightBaseline is the only mode in preflight.ps1 that writes the baseline, and it
# must refuse while a PnP fixture is supplying discovery: the fixture is not physical USB
# evidence, so a baseline recorded against it would be evidence about a document.
function Invoke-RecordBaseline {
    param(
        [string]$Name,
        [string[]]$InstanceIds,
        [string]$AdbDevices,
        [string]$Directory,
        [string]$FlightBody = ''
    )
    $fixture = Join-Path -Path $Directory -ChildPath ('record-pnp-' + $Name + '.json')
    $log     = Join-Path -Path $Directory -ChildPath ('argv-record-' + $Name + '.log')
    $ids     = @()
    foreach ($i in $InstanceIds) { $ids += $i }
    ConvertTo-Json -InputObject @($ids) -Depth 3 | Set-Content -LiteralPath $fixture -Encoding ASCII
    if (Test-Path -LiteralPath $log) { Remove-Item -LiteralPath $log -Force }

    $profileRoot  = Join-Path -Path $Directory -ChildPath ('localappdata-record-' + $Name)
    $baselinePath = Join-Path -Path $profileRoot -ChildPath $BaselineRelative
    $null = New-Item -ItemType Directory -Path (Split-Path -Parent $baselinePath) -Force

    $flightPath = Join-Path -Path $Directory -ChildPath ('flight-record-' + $Name + '.body')
    if ($FlightBody -ne '') { Set-Content -LiteralPath $flightPath -Value $FlightBody -Encoding ASCII }

    $env:g3workbench_FAKE_ADB_LOG = $log
    $env:g3workbench_FAKE_ADB_DEVICES = $AdbDevices
    $env:g3workbench_FAKE_ADB_FLIGHT_FILE = $flightPath
    $env:LOCALAPPDATA = $profileRoot

    # A refusal is a terminating error and lands on stderr, and with
    # $ErrorActionPreference = 'Stop' even a redirected native stderr becomes a terminating
    # NativeCommandError in this script. Two redirected files keep the refusal readable
    # instead of fatal: the exit code is the evidence, the text is the explanation.
    $outPath = Join-Path -Path $Directory -ChildPath ('record-stdout-' + $Name + '.log')
    $errPath = Join-Path -Path $Directory -ChildPath ('record-stderr-' + $Name + '.log')
    $argList = '-NoProfile -ExecutionPolicy Bypass -File "' + $PreflightPath +
               '" -Json -PnpFixture "' + $fixture + '" -RecordFlightBaseline'
    $proc = Start-Process -FilePath 'powershell' -ArgumentList $argList -NoNewWindow -Wait -PassThru `
        -RedirectStandardOutput $outPath -RedirectStandardError $errPath
    $outText = ''
    if (Test-Path -LiteralPath $outPath) { $outText = [string](Get-Content -LiteralPath $outPath -Raw) }
    $stderrText = ''
    if (Test-Path -LiteralPath $errPath) { $stderrText = [string](Get-Content -LiteralPath $errPath -Raw) }
    $logged = Read-ArgvLog -Path $log
    return [pscustomobject]@{
        Name            = $Name
        Text            = ($outText + "`n" + $stderrText)
        ExitCode        = $proc.ExitCode
        DeviceCalls     = @($logged.DeviceCalls)
        BaselinePath    = $baselinePath
        BaselineCreated = (Test-Path -LiteralPath $baselinePath -PathType Leaf)
    }
}

# ---------------------------------------------------------------------------------
# Run
# ---------------------------------------------------------------------------------
$root = Join-Path -Path ([System.IO.Path]::GetTempPath()) -ChildPath ('g3workbench-preflight-identity-' + [Guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root -Force

$originalPath = $env:PATH
$originalLog = $env:g3workbench_FAKE_ADB_LOG
$originalDevices = $env:g3workbench_FAKE_ADB_DEVICES
$originalFlightFile = $env:g3workbench_FAKE_ADB_FLIGHT_FILE
$originalProfile = $env:LOCALAPPDATA
$originalAdbPath = $null

try {
    Write-Output 'PREFLIGHT IDENTITY - row 1 decides which serial may be addressed'
    Write-Output ''

    Write-Output 'parser'
    Test-Parses -Path $PreflightPath -What 'preflight.ps1'
    Test-Parses -Path $SelfPath -What 'test-preflight-identity.ps1'
    Write-Output ''

    $exe = New-FakeAdb -Directory $root
    # The stub goes first so Get-Command adb resolves to it; the real platform-tools stay
    # behind it and are never reached in these runs.
    $env:PATH = $root + ';' + $originalPath
    $resolved = (Get-Command adb -ErrorAction SilentlyContinue).Source
    Assert-That -Case 'stub' -What 'adb on PATH resolves to the stub' -Passed ($null -ne $resolved -and $resolved -eq $exe) -Evidence ([string]$resolved)
    Write-Output ''

    # --- the reported bug: a parent and its MI children were all matched, and an
    # unrelated sole adb serial was adopted when the headset was absent -------------
    Write-Output 'identity'
    $pass = Invoke-Case -Name 'parent-and-mi' -InstanceIds ($ParentIds + $MiIds) -AdbDevices 'g3test000001' -Directory $root
    Assert-NineRows -Result $pass -Label 'parent+MI'
    $row1 = Get-Row -Result $pass -Id 1
    Assert-That -Case 'parent-and-mi' -What 'parent+MI children, adb serial equal ignoring case: row 1 PASS' `
        -Passed ($null -ne $row1 -and [string]$row1.result -eq 'PASS') -Evidence (Get-RowSummary -Result $pass)
    Assert-That -Case 'parent-and-mi' -What 'the match reaches the check: shell/exec-out were sent' `
        -Passed (-not $pass.DeviceCalls0) -Evidence ('device calls=' + $pass.DeviceCalls.Count)
    $addressed = @($pass.DeviceCalls | Where-Object { $_.Count -ge 2 -and $_[1] -eq 'g3test000001' })
    Assert-That -Case 'parent-and-mi' -What 'every device call names the matched adb serial' `
        -Passed ($addressed.Count -eq $pass.DeviceCalls.Count -and $pass.DeviceCalls.Count -gt 0) `
        -Evidence ((@($pass.DeviceCalls | ForEach-Object { $_[1] }) | Select-Object -Unique) -join ',')

    $miOnly = Invoke-Case -Name 'mi-only' -InstanceIds $MiIds -AdbDevices 'g3test000001' -Directory $root
    Assert-NineRows -Result $miOnly -Label 'MI only'
    $row1 = Get-Row -Result $miOnly -Id 1
    Assert-That -Case 'mi-only' -What 'MI children alone are not a parent: row 1 FAIL' `
        -Passed ($null -ne $row1 -and [string]$row1.result -eq 'FAIL') -Evidence (Get-RowSummary -Result $miOnly)
    Assert-That -Case 'mi-only' -What 'MI children alone: zero shell/exec-out' -Passed $miOnly.DeviceCalls0 `
        -Evidence ('device calls=' + $miOnly.DeviceCalls.Count)

    $unrelated = Invoke-Case -Name 'unrelated-serial' -InstanceIds @($ParentIds[0]) -AdbDevices '9ZZZUNRELATED' -Directory $root
    Assert-NineRows -Result $unrelated -Label 'wrong serial'
    $row1 = Get-Row -Result $unrelated -Id 1
    Assert-That -Case 'unrelated-serial' -What 'parent but different sole adb serial: row 1 FAIL' `
        -Passed ($null -ne $row1 -and [string]$row1.result -eq 'FAIL') -Evidence (Get-RowSummary -Result $unrelated)
    Assert-That -Case 'unrelated-serial' -What 'parent but different sole adb serial: zero shell/exec-out' -Passed $unrelated.DeviceCalls0 `
        -Evidence ('device calls=' + $unrelated.DeviceCalls.Count)

    $absent = Invoke-Case -Name 'no-parent' -InstanceIds @() -AdbDevices '9ZZZUNRELATED' -Directory $root
    Assert-NineRows -Result $absent -Label 'absent, unrelated device'
    $row1 = Get-Row -Result $absent -Id 1
    Assert-That -Case 'no-parent' -What 'no parent, unrelated device attached: row 1 FAIL not attached' `
        -Passed ($null -ne $row1 -and [string]$row1.result -eq 'FAIL' -and [string]$row1.observed -match 'not attached') `
        -Evidence (Get-RowSummary -Result $absent)
    Assert-That -Case 'no-parent' -What 'no parent, unrelated device attached: zero shell/exec-out' -Passed $absent.DeviceCalls0 `
        -Evidence ('device calls=' + $absent.DeviceCalls.Count)
    Assert-That -Case 'no-parent' -What 'no parent, unrelated device attached: the foreign serial is named' `
        -Passed ($null -ne $row1 -and [string]$row1.observed -match '9ZZZUNRELATED') -Evidence ([string]$row1.observed)

    $nothing = Invoke-Case -Name 'no-adb-device' -InstanceIds @() -AdbDevices '' -Directory $root
    Assert-NineRows -Result $nothing -Label 'absent, no adb device'
    Assert-That -Case 'no-adb-device' -What 'nothing attached: DEVICE-ABSENT is preserved (row 1 FAIL, rows 2-9 UNKNOWN)' `
        -Passed ($null -ne (Get-Row -Result $nothing -Id 1) -and
                 [string](Get-Row -Result $nothing -Id 1).result -eq 'FAIL' -and
                 (@($nothing.Document.checks | Where-Object { [string]$_.id -ne '1' -and [string]$_.result -ne 'UNKNOWN' }).Count -eq 0)) `
        -Evidence (Get-RowSummary -Result $nothing)
    Assert-That -Case 'no-adb-device' -What 'nothing attached: zero shell/exec-out' -Passed $nothing.DeviceCalls0 `
        -Evidence ('device calls=' + $nothing.DeviceCalls.Count)
    Assert-That -Case 'no-adb-device' -What 'the stub still answered devices (the seam was exercised)' `
        -Passed (@($nothing.Invocations | Where-Object { $_.Count -ge 1 -and $_[0] -eq 'devices' }).Count -ge 1) `
        -Evidence ('invocations=' + $nothing.Invocations.Count)

    $twoDevices = Invoke-Case -Name 'two-adb-devices' -InstanceIds @($ParentIds[0]) -AdbDevices ('G3TEST000001;9ZZZUNRELATED') -Directory $root
    Assert-NineRows -Result $twoDevices -Label 'two adb devices'
    $row1 = Get-Row -Result $twoDevices -Id 1
    Assert-That -Case 'two-adb-devices' -What 'two adb devices: row 1 FAIL ambiguous' `
        -Passed ($null -ne $row1 -and [string]$row1.result -eq 'FAIL' -and [string]$row1.observed -match 'ambiguous') `
        -Evidence (Get-RowSummary -Result $twoDevices)
    Assert-That -Case 'two-adb-devices' -What 'two adb devices: zero shell/exec-out' -Passed $twoDevices.DeviceCalls0 `
        -Evidence ('device calls=' + $twoDevices.DeviceCalls.Count)

    $twoParents = Invoke-Case -Name 'two-parents' -InstanceIds @($ParentIds[0], ('USB\' + $VidPid + '\3KJ4H9A0002B')) -AdbDevices 'G3TEST000001' -Directory $root
    Assert-NineRows -Result $twoParents -Label 'two parents'
    $row1 = Get-Row -Result $twoParents -Id 1
    Assert-That -Case 'two-parents' -What 'two parent nodes: row 1 FAIL ambiguous' `
        -Passed ($null -ne $row1 -and [string]$row1.result -eq 'FAIL' -and [string]$row1.observed -match 'ambiguous') `
        -Evidence (Get-RowSummary -Result $twoParents)
    Assert-That -Case 'two-parents' -What 'two parent nodes: zero shell/exec-out' -Passed $twoParents.DeviceCalls0 `
        -Evidence ('device calls=' + $twoParents.DeviceCalls.Count)

    # --- rows 5 and 9: the flight closure pair ------------------------------------
    # Both rows read one $flightClosure in preflight.ps1. Nothing about them may open
    # without the identity gate first naming a serial, so the first case below carries a
    # baseline and a device body that WOULD pass and still must not.
    Write-Output ''
    Write-Output 'flight rows 5/9 - identity first, then a saved baseline, then a different boot'

    $passBase    = New-BaselineObject -Serial $FlightSerial -BootId $BootOld -Index '1' -Markers @('cur_flight_is_1')
    $passBody    = New-FlightBody -BootId $BootNew -Index '2' -Markers @('cur_flight_is_2')
    $silentBody  = New-FlightBody -BootId $BootNew -Index '1' -Markers @()

    $mismatch = Invoke-Case -Name 'flight-mismatch' -InstanceIds @($ParentIds[0]) -AdbDevices $ForeignSerial `
        -Directory $root -FlightBody $passBody -Baseline $passBase
    Assert-NineRows -Result $mismatch -Label 'rows 5/9, mismatched identity'
    $row1 = Get-Row -Result $mismatch -Id 1
    Assert-That -Case 'flight-mismatch' -What 'mismatched identity: row 1 FAIL, so no serial reaches rows 5/9' `
        -Passed ($null -ne $row1 -and [string]$row1.result -eq 'FAIL') -Evidence (Get-RowSummary -Result $mismatch)
    Assert-FlightRows -Result $mismatch -Label 'rows 5/9, mismatched identity' -Expected 'UNKNOWN'
    Assert-That -Case 'flight-mismatch' -What 'mismatched identity: zero shell/exec-out, so the flight read never ran' `
        -Passed ($mismatch.DeviceCalls0 -and -not (Test-FlightScriptSent -Result $mismatch)) `
        -Evidence ('device calls=' + $mismatch.DeviceCalls.Count)
    Assert-That -Case 'flight-mismatch' -What 'mismatched identity: the baseline on disk is never even read into a PASS' `
        -Passed ($null -ne (Get-Row -Result $mismatch -Id 9) -and ([string](Get-Row -Result $mismatch -Id 9).observed) -notmatch $BootNew) `
        -Evidence ([string](Get-Row -Result $mismatch -Id 9).observed)

    # No saved baseline at all: the read is good and the gate still refuses.
    $noBase = Invoke-Case -Name 'flight-no-baseline' -InstanceIds @($ParentIds[0]) -AdbDevices $FlightSerial `
        -Directory $root -FlightBody $passBody
    Assert-NineRows -Result $noBase -Label 'rows 5/9, no baseline'
    Assert-That -Case 'flight-no-baseline' -What 'identity PASS: row 1 PASS, so the flight read is reachable' `
        -Passed ([string](Get-Row -Result $noBase -Id 1).result -eq 'PASS') -Evidence (Get-RowSummary -Result $noBase)
    Assert-FlightRows -Result $noBase -Label 'rows 5/9, no baseline' -Expected 'UNKNOWN' `
        -Evidence @('saved pre-reboot', 'STORAGE-MAP.md:183')
    Assert-That -Case 'flight-no-baseline' -What 'the fixed flight shell was actually sent to the device' `
        -Passed (Test-FlightScriptSent -Result $noBase) -Evidence ('device calls=' + $noBase.DeviceCalls.Count)
    Assert-That -Case 'flight-no-baseline' -What 'row 5 reports the observed active log, so the read was good and only the baseline is missing' `
        -Passed ([string](Get-Row -Result $noBase -Id 5).observed -match 'cur_flight_is_2') `
        -Evidence ([string](Get-Row -Result $noBase -Id 5).observed)
    Assert-That -Case 'flight-no-baseline' -What 'a plain run creates no baseline of its own' `
        -Passed (-not (Test-Path -LiteralPath $noBase.BaselinePath -PathType Leaf)) -Evidence $noBase.BaselinePath

    # A baseline that belongs to another headset proves nothing about this one.
    $foreignBase = New-BaselineObject -Serial $ForeignSerial -BootId $BootOld -Index '1' -Markers @('cur_flight_is_1')
    $foreign = Invoke-Case -Name 'flight-foreign-baseline' -InstanceIds @($ParentIds[0]) -AdbDevices $FlightSerial `
        -Directory $root -FlightBody $passBody -Baseline $foreignBase
    Assert-NineRows -Result $foreign -Label 'rows 5/9, foreign baseline'
    Assert-FlightRows -Result $foreign -Label 'rows 5/9, foreign baseline' -Expected 'UNKNOWN' `
        -Evidence @($ForeignSerial, $FlightSerial, 'proves nothing about this device')

    # Both reads inside one kernel boot: the reboot this gate never performs is the missing
    # half, so no amount of index movement is closure evidence.
    $sameBoot = Invoke-Case -Name 'flight-same-boot' -InstanceIds @($ParentIds[0]) -AdbDevices $FlightSerial `
        -Directory $root -FlightBody (New-FlightBody -BootId $BootOld -Index '1' -Markers @('cur_flight_is_1')) `
        -Baseline $passBase
    Assert-NineRows -Result $sameBoot -Label 'rows 5/9, one boot'
    Assert-FlightRows -Result $sameBoot -Label 'rows 5/9, one boot' -Expected 'UNKNOWN' `
        -Evidence @('share kernel boot id', $BootOld)

    # A baseline that does not parse is not a baseline.
    $brokenBase = Invoke-Case -Name 'flight-broken-baseline' -InstanceIds @($ParentIds[0]) -AdbDevices $FlightSerial `
        -Directory $root -FlightBody $passBody -BaselineText '{ "Serial": '
    Assert-NineRows -Result $brokenBase -Label 'rows 5/9, broken baseline'
    Assert-FlightRows -Result $brokenBase -Label 'rows 5/9, broken baseline' -Expected 'UNKNOWN'
    $warned = @($brokenBase.Document.warnings | Where-Object { [string]$_ -match 'Cannot read the saved flight baseline' })
    Assert-That -Case 'flight-broken-baseline' -What 'an unreadable baseline is reported as a warning, not swallowed' `
        -Passed ($warned.Count -eq 1) -Evidence (@($brokenBase.Document.warnings) -join ' | ')

    # A device answer that is not the fixed script's output proves nothing. Row 5 records
    # what the read itself yielded, which is the half the baseline cannot supply.
    $garbage = Invoke-Case -Name 'flight-garbage' -InstanceIds @($ParentIds[0]) -AdbDevices $FlightSerial `
        -Directory $root -FlightBody 'garbage' -Baseline $passBase
    Assert-NineRows -Result $garbage -Label 'rows 5/9, unreadable read'
    Assert-FlightRows -Result $garbage -Label 'rows 5/9, unreadable read' -Expected 'UNKNOWN'
    Assert-That -Case 'flight-garbage' -What 'unreadable read: row 5 says the observation itself could not be read' `
        -Passed ([string](Get-Row -Result $garbage -Id 5).observed -match 'could not be read') `
        -Evidence ([string](Get-Row -Result $garbage -Id 5).observed)

    # The two states STORAGE-MAP.md:183 step 5 actually names.
    $advanced = Invoke-Case -Name 'flight-index-advanced' -InstanceIds @($ParentIds[0]) -AdbDevices $FlightSerial `
        -Directory $root -FlightBody $passBody -Baseline $passBase
    Assert-NineRows -Result $advanced -Label 'rows 5/9, index advanced'
    Assert-FlightRows -Result $advanced -Label 'rows 5/9, index advanced' -Expected 'PASS' `
        -Evidence @($BootOld, $BootNew, 'advanced 1 -> 2', 'STORAGE-MAP.md:183', 'protected', 'no cleanup')
    Assert-That -Case 'flight-index-advanced' -What 'PASS is carried by a real device read, not by the baseline alone' `
        -Passed (Test-FlightScriptSent -Result $advanced) -Evidence ('device calls=' + $advanced.DeviceCalls.Count)
    Assert-That -Case 'flight-index-advanced' -What 'PASS does not rewrite the baseline it consumed' `
        -Passed ((Test-Path -LiteralPath $advanced.BaselinePath -PathType Leaf) -and
                 (([System.IO.File]::ReadAllText($advanced.BaselinePath)) -match '"Index":"1"')) `
        -Evidence $advanced.BaselinePath

    $markerGone = Invoke-Case -Name 'flight-marker-gone' -InstanceIds @($ParentIds[0]) -AdbDevices $FlightSerial `
        -Directory $root -FlightBody $silentBody -Baseline $passBase
    Assert-NineRows -Result $markerGone -Label 'rows 5/9, marker gone'
    Assert-FlightRows -Result $markerGone -Label 'rows 5/9, marker gone' -Expected 'PASS' `
        -Evidence @('cur_flight_is_1', 'gone', 'STORAGE-MAP.md:183')

    # The state the evidence positively refutes: a different boot that changed nothing.
    $stillActive = Invoke-Case -Name 'flight-still-active' -InstanceIds @($ParentIds[0]) -AdbDevices $FlightSerial `
        -Directory $root -FlightBody (New-FlightBody -BootId $BootNew -Index '1' -Markers @('cur_flight_is_1')) `
        -Baseline $passBase
    Assert-NineRows -Result $stillActive -Label 'rows 5/9, still active'
    Assert-FlightRows -Result $stillActive -Label 'rows 5/9, still active' -Expected 'FAIL' `
        -Evidence @('did not close', 'untouchable', 'no cleanup')

    # PASS must be unreachable everywhere else in this section.
    $quiet = @($noBase, $foreign, $sameBoot, $brokenBase, $garbage, $stillActive)
    $strayPass = @()
    foreach ($c in $quiet) {
        foreach ($id in @('5', '9')) {
            $r = Get-Row -Result $c -Id ([int]$id)
            if ($null -ne $r -and [string]$r.result -eq 'PASS') { $strayPass += ($c.Name + '/' + $id) }
        }
    }
    $strayEvidence = (($quiet | ForEach-Object { [string]$_.Name + '[' + (Get-RowSummary -Result $_) + ']' }) -join ' ')
    Assert-That -Case 'flight-pass-discipline' -What 'rows 5/9 PASS on none of the six states that do not prove closure' `
        -Passed ($strayPass.Count -eq 0) -Evidence ('stray=' + ($strayPass -join ',') + ' ' + $strayEvidence)

    # --- -RecordFlightBaseline: the one writing mode ------------------------------
    # It records the baseline, so it has to refuse the test seam outright: a baseline taken
    # against a fixture would be evidence about a JSON document, not about a headset.
    Write-Output ''
    Write-Output 'record baseline - refused while discovery is a fixture'

    $recordLive = Invoke-RecordBaseline -Name 'identity-would-pass' -InstanceIds @($ParentIds[0]) `
        -AdbDevices $FlightSerial -Directory $root `
        -FlightBody (New-FlightBody -BootId $BootOld -Index '1' -Markers @('cur_flight_is_1'))
    Assert-That -Case 'record-fixture' -What 'record mode refuses although the fixture identity would pass' `
        -Passed ($recordLive.ExitCode -ne 0) -Evidence ('exit=' + $recordLive.ExitCode)
    Assert-That -Case 'record-fixture' -What 'the refusal names physical USB discovery as the precondition' `
        -Passed ($recordLive.Text -match 'physical USB discovery') -Evidence ($recordLive.Text)
    Assert-That -Case 'record-fixture' -What 'no baseline file is created under a disposable LOCALAPPDATA' `
        -Passed (-not $recordLive.BaselineCreated) -Evidence $recordLive.BaselinePath
    Assert-That -Case 'record-fixture' -What 'the refusal happens before any device command' `
        -Passed ($recordLive.DeviceCalls.Count -eq 0) -Evidence ('device calls=' + $recordLive.DeviceCalls.Count)

    $recordMismatch = Invoke-RecordBaseline -Name 'identity-mismatch' -InstanceIds @($ParentIds[0]) `
        -AdbDevices $ForeignSerial -Directory $root `
        -FlightBody (New-FlightBody -BootId $BootOld -Index '1' -Markers @('cur_flight_is_1'))
    Assert-That -Case 'record-fixture' -What 'record mode still refuses when the identity also disagrees' `
        -Passed ($recordMismatch.ExitCode -ne 0 -and -not $recordMismatch.BaselineCreated) `
        -Evidence ('exit=' + $recordMismatch.ExitCode + ' created=' + $recordMismatch.BaselineCreated)
    Assert-That -Case 'record-fixture' -What 'nothing was written to the profile in either refusal' `
        -Passed ((-not $recordLive.BaselineCreated) -and (-not $recordMismatch.BaselineCreated)) `
        -Evidence ($recordLive.BaselinePath)

    Write-Output ''
}
finally {
    $env:PATH = $originalPath
    $env:g3workbench_FAKE_ADB_LOG = $originalLog
    $env:g3workbench_FAKE_ADB_DEVICES = $originalDevices
    $env:g3workbench_FAKE_ADB_FLIGHT_FILE = $originalFlightFile
    $env:LOCALAPPDATA = $originalProfile
    if ($KeepTemp) {
        Write-Output ('kept: ' + $root)
    }
    else {
        Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
    }
}

Write-Output ('SUMMARY: ' + $script:Checks + ' assertions, ' + $script:Failures + ' failed')
if ($script:Failures -gt 0) {
    Write-Output 'IDENTITY GATE: FAIL'
    exit 1
}
Write-Output 'IDENTITY GATE: PASS'
exit 0
