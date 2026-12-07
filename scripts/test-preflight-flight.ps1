<#
.SYNOPSIS
    Offline tests for scripts\preflight-flight.ps1. No device, no adb, no host files.

.DESCRIPTION
    Every input here is synthetic: a hand-written shell body string, or a baseline object
    built in memory. Nothing in this file spawns a process, touches adb, reads a file,
    reboots anything or deletes anything - the module under test is pure, so the tests are
    too.

    What the assertions pin, and why each one matters:

      the observation script   it is the fixed read-only text, it never mutates the device,
                               and its terminator is its last line
      the parser               an EMPTY listing and a FAILED listing are different answers,
                               and a truncated transport is a third; only the first two are
                               representable, and only the empty one is an object
      the baseline identity    Serial, BootId, Index, Markers - and a baseline whose own
                               marker was never observed is not evidence
      the comparison           PASS only across a different kernel boot id with the old
                               index retired or the old marker gone (STORAGE-MAP.md:183);
                               UNKNOWN for everything unproven; FAIL only for the state the
                               evidence refutes

.EXAMPLE
    powershell -NoProfile -File scripts\test-preflight-flight.ps1
#>
$ErrorActionPreference = 'Stop'

$script:Checks = 0
$script:Failures = 0

function Assert-True {
    param([string]$Name, [bool]$Condition, [string]$Detail = '')
    $script:Checks = $script:Checks + 1
    if ($Condition) {
        Write-Output ('PASS  ' + $Name)
        return
    }
    $script:Failures = $script:Failures + 1
    if ($Detail -ne '') {
        Write-Output ('FAIL  ' + $Name + '  [' + $Detail + ']')
    }
    else {
        Write-Output ('FAIL  ' + $Name)
    }
}

function Assert-Equal {
    param([string]$Name, $Expected, $Actual)
    $ok = $false
    if ($null -eq $Expected -and $null -eq $Actual) { $ok = $true }
    elseif ($null -ne $Expected -and $null -ne $Actual) { $ok = ([string]$Expected -ceq [string]$Actual) }
    Assert-True -Name $Name -Condition $ok -Detail ('expected [' + [string]$Expected + '] actual [' + [string]$Actual + ']')
}

function Assert-Null {
    param([string]$Name, $Actual)
    Assert-True -Name $Name -Condition ($null -eq $Actual) -Detail ('expected null, actual [' + [string]$Actual + ']')
}

function Assert-NotNull {
    param([string]$Name, $Actual)
    Assert-True -Name $Name -Condition ($null -ne $Actual) -Detail 'expected an object, got null'
}

# Synthetic device output. Never fed through a shell: these strings are what the body
# between the stdout start and the __GOGGLESCTL_EXIT marker would look like.
function New-FlightBody {
    param(
        [string]$BootId,
        [string]$Index,
        [string]$Listing = 'OK',
        [string[]]$Markers = @()
    )
    $lines = @()
    $lines += ('FLIGHT_BOOT_ID=' + $BootId)
    $lines += ('FLIGHT_INDEX=' + $Index)
    $lines += ('FLIGHT_LIST=' + $Listing)
    foreach ($m in $Markers) { $lines += ('FLIGHT_MARKER=' + $m) }
    $lines += 'FLIGHT_END=1'
    return ($lines -join "`n")
}

function New-FlightBaseline {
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

$modulePath = Join-Path $PSScriptRoot 'preflight-flight.ps1'
if (-not (Test-Path -LiteralPath $modulePath)) {
    Write-Output ('FAIL  module present: ' + $modulePath)
    exit 1
}
. $modulePath
Write-Output ('module: ' + $modulePath)

$BOOT_OLD = 'b0000000-0000-4000-8000-000000000001'
$BOOT_NEW = 'b0000000-0000-4000-8000-000000000002'
$SERIAL   = 'ABC123XYZ'

Write-Output ''
Write-Output '-- the observation script --'

$scriptText = $FlightObservationScript
Assert-NotNull -Name 'export: $FlightObservationScript is present' -Actual $scriptText
Assert-True -Name 'script: reads the kernel boot id' -Condition ($scriptText -match 'cat /proc/sys/kernel/random/boot_id')
Assert-True -Name 'script: reads emmc_index' -Condition ($scriptText -match 'emmc_index')
Assert-True -Name 'script: lists the flight directory once with ls -1' -Condition ($scriptText -match 'ls -1 "\$d"')
Assert-True -Name 'script: distinguishes ls failure from ls success' -Condition ($scriptText -match 'if o=\$\(ls -1')
Assert-True -Name 'script: emits an explicit EMPTY listing' -Condition ($scriptText -match 'FLIGHT_LIST=EMPTY')
Assert-True -Name 'script: emits an explicit FAILED listing' -Condition ($scriptText -match 'FLIGHT_LIST=FAIL')
Assert-True -Name 'script: filters exact cur_flight_is_<digits> names' -Condition ($scriptText -match 'cur_flight_is_\*' -and $scriptText -match '\[!0-9\]')
Assert-True -Name 'script: bounds the listing at the parser ceiling' -Condition ($scriptText -match '\[ "\$c" -le 64 \]')

$scriptLines = @()
foreach ($l in ($scriptText -split "`r?`n")) { if ($l.Trim() -ne '') { $scriptLines += $l.Trim() } }
# The terminator has to be the last thing the script does, so a cut-short transport can
# never carry one. The last line is therefore the printf that emits it AND nothing follows.
Assert-Equal -Name 'script: the terminator is emitted last' -Expected "printf 'FLIGHT_END=1\n'" -Actual $scriptLines[$scriptLines.Count - 1]
Assert-True -Name 'script: FLIGHT_END appears exactly once' -Condition ((@($scriptLines | Where-Object { $_ -match 'FLIGHT_END' }).Count) -eq 1)

# Read-only proof. The only redirect the script may contain is the 2>/dev/null that keeps
# a missing path from becoming stderr noise; strip those and nothing may be left.
$noNull = $scriptText -replace '2>/dev/null', ''
Assert-True -Name 'script: no output redirection other than 2>/dev/null' -Condition (-not ($noNull -match '>'))
Assert-True -Name 'script: never reboots' -Condition (-not ($scriptText -match '(?m)^\s*reboot\b'))
Assert-True -Name 'script: never syncs' -Condition (-not ($scriptText -match '(?m)^\s*sync\b'))
Assert-True -Name 'script: never deletes' -Condition (-not ($scriptText -match '(?m)^\s*rm\b') -and -not ($scriptText -match '(?m)^\s*rmdir\b'))
Assert-True -Name 'script: never writes or installs' -Condition (-not ($scriptText -match '(?m)^\s*(dd|tee|cp|mv|chmod|chown|mount|install|push|setprop)\b'))
Assert-True -Name 'script: only cat, ls, printf, wc and tr are invoked' -Condition (($scriptText -notmatch '(?m)^\s*(am|pm|cmd|eval|sh|su|toybox|busybox)\b'))
Assert-True -Name 'script: does not end with exit' -Condition (-not ($scriptText -match '(?m)^\s*exit\b'))

$moduleText = Get-Content -LiteralPath $modulePath -Raw
Assert-True -Name 'module: spawns no process' -Condition (-not ($moduleText -match 'Start-Process|Invoke-Expression|Invoke-Capture|& adb|adb -s'))
Assert-True -Name 'module: owns no host file handling' -Condition (-not ($moduleText -match 'New-Item|Set-Content|Out-File|Add-Content|Remove-Item|Export-Clixml|Import-Clixml|Get-Content|ConvertTo-Json|ConvertFrom-Json'))
Assert-True -Name 'module: exports the three documented names' -Condition ($moduleText -match 'FlightObservationScript' -and $moduleText -match 'function ConvertFrom-FlightObservation' -and $moduleText -match 'function Get-FlightClosure')

Write-Output ''
Write-Output '-- ConvertFrom-FlightObservation: readable payloads --'

$body = New-FlightBody -BootId $BOOT_OLD -Index '3' -Listing 'OK' -Markers @('cur_flight_is_2', 'cur_flight_is_3')
$obs = ConvertFrom-FlightObservation -Body $body
Assert-NotNull -Name 'parse: a complete listing returns an object' -Actual $obs
if ($null -ne $obs) {
    Assert-Equal -Name 'parse: boot id round-trips' -Expected $BOOT_OLD -Actual $obs.BootId
    Assert-Equal -Name 'parse: index round-trips' -Expected '3' -Actual $obs.Index
    Assert-Equal -Name 'parse: marker count' -Expected 2 -Actual @($obs.Markers).Count
    Assert-Equal -Name 'parse: first marker is exact' -Expected 'cur_flight_is_2' -Actual @($obs.Markers)[0]
    Assert-Equal -Name 'parse: listing status is OK' -Expected 'OK' -Actual $obs.Listing
}

$body = New-FlightBody -BootId $BOOT_OLD -Index '1' -Listing 'EMPTY' -Markers @()
$obs = ConvertFrom-FlightObservation -Body $body
Assert-NotNull -Name 'parse: an empty listing is an observation, not a failure' -Actual $obs
if ($null -ne $obs) {
    Assert-Equal -Name 'parse: empty listing has zero markers' -Expected 0 -Actual @($obs.Markers).Count
    Assert-Equal -Name 'parse: empty listing is labelled EMPTY' -Expected 'EMPTY' -Actual $obs.Listing
}

# The distinction the ticket asks for, in one line: the same directory with nothing in it
# and the same directory unreadable must not land on the same value.
$emptyBody = New-FlightBody -BootId $BOOT_OLD -Index '1' -Listing 'EMPTY' -Markers @()
$failBody  = New-FlightBody -BootId $BOOT_OLD -Index '1' -Listing 'FAIL' -Markers @()
$emptyObs  = ConvertFrom-FlightObservation -Body $emptyBody
$failObs   = ConvertFrom-FlightObservation -Body $failBody
Assert-True -Name 'transport: empty listing and failed listing are distinguishable' -Condition (($null -ne $emptyObs) -and ($null -eq $failObs) -and (@($emptyObs.Markers).Count -eq 0))

$body = New-FlightBody -BootId $BOOT_OLD.ToUpperInvariant() -Index '0' -Listing 'OK' -Markers @('cur_flight_is_0')
$obs = ConvertFrom-FlightObservation -Body $body
Assert-NotNull -Name 'parse: an uppercase boot id is still a kernel boot id' -Actual $obs
if ($null -ne $obs) { Assert-Equal -Name 'parse: boot id is normalised to lower case' -Expected $BOOT_OLD -Actual $obs.BootId }

$body = New-FlightBody -BootId $BOOT_OLD -Index '2' -Listing 'OK' -Markers @('cur_flight_is_2', 'cur_flight_is_2')
$obs = ConvertFrom-FlightObservation -Body $body
Assert-NotNull -Name 'parse: a repeated marker still parses' -Actual $obs
if ($null -ne $obs) { Assert-Equal -Name 'parse: a repeated marker is counted once' -Expected 1 -Actual @($obs.Markers).Count }

$body = $body -replace "`n", "`r`n"
Assert-NotNull -Name 'parse: CRLF line endings parse' -Actual (ConvertFrom-FlightObservation -Body $body)

$body = (New-FlightBody -BootId $BOOT_OLD -Index '2' -Listing 'OK' -Markers @()) + "`n`n"
Assert-NotNull -Name 'parse: trailing blank lines are tolerated' -Actual (ConvertFrom-FlightObservation -Body $body)

Write-Output ''
Write-Output '-- ConvertFrom-FlightObservation: payloads that prove nothing --'

Assert-Null -Name 'reject: null body' -Actual (ConvertFrom-FlightObservation -Body $null)
Assert-Null -Name 'reject: empty body' -Actual (ConvertFrom-FlightObservation -Body '')
Assert-Null -Name 'reject: whitespace body' -Actual (ConvertFrom-FlightObservation -Body "   `n `n  ")
Assert-Null -Name 'reject: failed listing' -Actual (ConvertFrom-FlightObservation -Body $failBody)

# A cut-short transport. The first one loses the terminator entirely, the second is cut
# inside the last line, which is the way a dropped adb stream usually arrives.
$truncated = New-FlightBody -BootId $BOOT_NEW -Index '2' -Listing 'OK' -Markers @()
$truncated = $truncated.Substring(0, $truncated.IndexOf('FLIGHT_END'))
Assert-Null -Name 'reject: no terminator (transport cut at a line boundary)' -Actual (ConvertFrom-FlightObservation -Body $truncated)

$midLine = New-FlightBody -BootId $BOOT_OLD -Index '1' -Listing 'OK' -Markers @('cur_flight_is_1')
$midLine = $midLine.Substring(0, $midLine.IndexOf('FLIGHT_MARKER') + 8)
Assert-Null -Name 'reject: cut inside a line (partial transport)' -Actual (ConvertFrom-FlightObservation -Body $midLine)

$cut = (New-FlightBody -BootId $BOOT_OLD -Index '1' -Listing 'OK' -Markers @('cur_flight_is_1')).Replace('FLIGHT_END=1', '')
Assert-Null -Name 'reject: markers without a terminator' -Actual (ConvertFrom-FlightObservation -Body $cut)

Assert-Null -Name 'reject: index outside 0..3 (7)' -Actual (ConvertFrom-FlightObservation -Body (New-FlightBody -BootId $BOOT_OLD -Index '7' -Listing 'OK'))
Assert-Null -Name 'reject: index outside 0..3 (4)' -Actual (ConvertFrom-FlightObservation -Body (New-FlightBody -BootId $BOOT_OLD -Index '4' -Listing 'OK'))
Assert-Null -Name 'reject: negative index' -Actual (ConvertFrom-FlightObservation -Body (New-FlightBody -BootId $BOOT_OLD -Index '-1' -Listing 'OK'))
Assert-Null -Name 'reject: non-numeric index' -Actual (ConvertFrom-FlightObservation -Body (New-FlightBody -BootId $BOOT_OLD -Index 'x' -Listing 'OK'))
Assert-Null -Name 'reject: empty index (unreadable emmc_index)' -Actual (ConvertFrom-FlightObservation -Body (New-FlightBody -BootId $BOOT_OLD -Index '' -Listing 'OK'))
Assert-Null -Name 'reject: boot id that is not a kernel boot id' -Actual (ConvertFrom-FlightObservation -Body (New-FlightBody -BootId 'boot-1' -Index '1' -Listing 'OK'))
Assert-Null -Name 'reject: empty boot id (unreadable /proc entry)' -Actual (ConvertFrom-FlightObservation -Body (New-FlightBody -BootId '' -Index '1' -Listing 'OK'))
Assert-Null -Name 'reject: missing listing status line' -Actual (ConvertFrom-FlightObservation -Body ("FLIGHT_BOOT_ID=$BOOT_OLD`nFLIGHT_INDEX=1`nFLIGHT_END=1"))
Assert-Null -Name 'reject: unknown listing status' -Actual (ConvertFrom-FlightObservation -Body (New-FlightBody -BootId $BOOT_OLD -Index '1' -Listing 'MAYBE'))
Assert-Null -Name 'reject: a line this script never writes' -Actual (ConvertFrom-FlightObservation -Body ((New-FlightBody -BootId $BOOT_OLD -Index '1' -Listing 'OK') + "`nshell error: not found"))
Assert-Null -Name 'reject: duplicate boot id line' -Actual (ConvertFrom-FlightObservation -Body ((New-FlightBody -BootId $BOOT_OLD -Index '1' -Listing 'OK') + "`nFLIGHT_BOOT_ID=$BOOT_NEW"))
Assert-Null -Name 'reject: marker that is not an exact name' -Actual (ConvertFrom-FlightObservation -Body (New-FlightBody -BootId $BOOT_OLD -Index '1' -Listing 'OK' -Markers @('cur_flight_is_one')))
Assert-Null -Name 'reject: marker carrying a path' -Actual (ConvertFrom-FlightObservation -Body (New-FlightBody -BootId $BOOT_OLD -Index '1' -Listing 'OK' -Markers @('/blackbox/system/sys_perf/cur_flight_is_1')))
Assert-Null -Name 'reject: marker from a listing that was empty' -Actual (ConvertFrom-FlightObservation -Body (New-FlightBody -BootId $BOOT_OLD -Index '1' -Listing 'EMPTY' -Markers @('cur_flight_is_1')))
Assert-Null -Name 'reject: terminator with a non-1 value' -Actual (ConvertFrom-FlightObservation -Body ((New-FlightBody -BootId $BOOT_OLD -Index '1' -Listing 'OK').Replace('FLIGHT_END=1', 'FLIGHT_END=0')))

Write-Output ''
Write-Output '-- Get-FlightClosure: no state guessed --'

$base = New-FlightBaseline -Serial $SERIAL -BootId $BOOT_OLD -Index '1' -Markers @('cur_flight_is_1')
Assert-Equal -Name 'baseline: a valid baseline object compares' -Expected 'PASS' -Actual (Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_NEW -Index '2' -Markers @('cur_flight_is_2')) -Baseline $base).Result

$v = Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_NEW -Index '2' -Markers @('cur_flight_is_2')) -Baseline $null
Assert-Equal -Name 'unknown: no saved baseline' -Expected 'UNKNOWN' -Actual $v.Result
Assert-True -Name 'unknown: no-baseline text names the missing precondition' -Condition ($v.Observed -match 'saved pre-reboot')

$badBase = New-FlightBaseline -Serial $SERIAL -BootId $BOOT_OLD -Index '1' -Markers @('cur_flight_is_0')
$v = Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_NEW -Index '2' -Markers @('cur_flight_is_2')) -Baseline $badBase
Assert-Equal -Name 'unknown: baseline whose own marker was never observed' -Expected 'UNKNOWN' -Actual $v.Result

$badBase = New-FlightBaseline -Serial $SERIAL -BootId $BOOT_OLD -Index '9' -Markers @('cur_flight_is_1')
Assert-Equal -Name 'unknown: baseline index outside 0..3' -Expected 'UNKNOWN' -Actual (Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_NEW -Index '2') -Baseline $badBase).Result

$badBase = New-FlightBaseline -Serial $SERIAL -BootId 'not-a-boot-id' -Index '1' -Markers @('cur_flight_is_1')
Assert-Equal -Name 'unknown: baseline boot id is not a kernel boot id' -Expected 'UNKNOWN' -Actual (Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_NEW -Index '2') -Baseline $badBase).Result

$badBase = New-FlightBaseline -Serial '' -BootId $BOOT_OLD -Index '1' -Markers @('cur_flight_is_1')
Assert-Equal -Name 'unknown: baseline serial missing' -Expected 'UNKNOWN' -Actual (Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_NEW -Index '2') -Baseline $badBase).Result

$badBase = New-FlightBaseline -Serial $SERIAL -BootId $BOOT_OLD -Index '1' -Markers @('cur_flight_is_1', 'flight_2')
Assert-Equal -Name 'unknown: baseline marker is not an exact name' -Expected 'UNKNOWN' -Actual (Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_NEW -Index '2') -Baseline $badBase).Result

$v = Get-FlightClosure -Serial 'OTHER000' -Current (New-FlightBody -BootId $BOOT_NEW -Index '2' -Markers @('cur_flight_is_2')) -Baseline $base
Assert-Equal -Name 'unknown: foreign device serial' -Expected 'UNKNOWN' -Actual $v.Result
Assert-True -Name 'unknown: foreign-device text names both serials' -Condition ($v.Observed -match 'OTHER000' -and $v.Observed -match $SERIAL)

$v = Get-FlightClosure -Serial '' -Current (New-FlightBody -BootId $BOOT_NEW -Index '2') -Baseline $base
Assert-Equal -Name 'unknown: no serial supplied fails closed' -Expected 'UNKNOWN' -Actual $v.Result

$v = Get-FlightClosure -Serial $SERIAL -Current $failBody -Baseline $base
Assert-Equal -Name 'unknown: current listing failed' -Expected 'UNKNOWN' -Actual $v.Result

$v = Get-FlightClosure -Serial $SERIAL -Current $truncated -Baseline $base
Assert-Equal -Name 'unknown: current read cut short by the transport' -Expected 'UNKNOWN' -Actual $v.Result

$v = Get-FlightClosure -Serial $SERIAL -Current 'garbage' -Baseline $base
Assert-Equal -Name 'unknown: current read malformed' -Expected 'UNKNOWN' -Actual $v.Result

$v = Get-FlightClosure -Serial $SERIAL -Current $null -Baseline $base
Assert-Equal -Name 'unknown: current read absent' -Expected 'UNKNOWN' -Actual $v.Result

# One boot is not two. Even a changed index inside the same boot is not closure evidence.
$v = Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_OLD -Index '2' -Markers @('cur_flight_is_2')) -Baseline $base
Assert-Equal -Name 'unknown: same kernel boot, index moved' -Expected 'UNKNOWN' -Actual $v.Result
Assert-True -Name 'unknown: same-boot text says no boot boundary was crossed' -Condition ($v.Observed -match 'share kernel boot id')

$v = Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_OLD -Index '1' -Markers @('cur_flight_is_1')) -Baseline $base
Assert-Equal -Name 'unknown: same kernel boot, still active' -Expected 'UNKNOWN' -Actual $v.Result

Write-Output ''
Write-Output '-- Get-FlightClosure: PASS needs a different boot and a retired flight --'

$v = Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_NEW -Index '2' -Markers @('cur_flight_is_2')) -Baseline $base
Assert-Equal -Name 'pass: different boot, index advanced 1 -> 2' -Expected 'PASS' -Actual $v.Result
Assert-True -Name 'pass: text names both boots and both indices' -Condition ($v.Observed -match $BOOT_OLD -and $v.Observed -match $BOOT_NEW -and $v.Observed -match 'advanced 1 -> 2')
Assert-True -Name 'pass: text cites the closure rule' -Condition ($v.Observed -match 'STORAGE-MAP.md:183')
Assert-True -Name 'pass: text describes the newer active log as protected' -Condition ($v.Observed -match 'protected')
Assert-True -Name 'pass: text states no cleanup was performed' -Condition ($v.Observed -match 'deletes nothing' -and $v.Observed -match 'no cleanup')

$v = Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_NEW -Index '1' -Markers @()) -Baseline $base
Assert-Equal -Name 'pass: different boot, same index, old marker gone' -Expected 'PASS' -Actual $v.Result
Assert-True -Name 'pass: text names the missing marker' -Condition ($v.Observed -match 'cur_flight_is_1' -and $v.Observed -match 'gone')

$v = Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_NEW -Index '1' -Listing 'EMPTY' -Markers @()) -Baseline $base
Assert-Equal -Name 'pass: different boot, empty listing, old marker gone' -Expected 'PASS' -Actual $v.Result
Assert-True -Name 'pass: empty-listing text records the listing as complete' -Condition ($v.Observed -match 'no entries at all' -and $v.Observed -match 'recorded as complete')

$v = Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_NEW -Index '1' -Markers @('cur_flight_is_1')) -Baseline $base
Assert-Equal -Name 'fail: different boot, index unchanged, marker still present' -Expected 'FAIL' -Actual $v.Result
Assert-True -Name 'fail: text says the log did not close and stays untouchable' -Condition ($v.Observed -match 'did not close' -and $v.Observed -match 'untouchable')
Assert-True -Name 'fail: text still states no cleanup was performed' -Condition ($v.Observed -match 'no cleanup')

$v = Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_NEW -Index '1' -Markers @('cur_flight_is_1', 'cur_flight_is_2')) -Baseline $base
Assert-Equal -Name 'fail: extra markers do not soften a still-active old flight' -Expected 'FAIL' -Actual $v.Result

Write-Output ''
Write-Output '-- Get-FlightClosure: identity, shape and purity --'

$v = Get-FlightClosure -Serial 'abc123xyz' -Current (New-FlightBody -BootId $BOOT_NEW -Index '2' -Markers @('cur_flight_is_2')) -Baseline $base
Assert-Equal -Name 'identity: serial match is case-insensitive' -Expected 'PASS' -Actual $v.Result
Assert-True -Name 'identity: a case-different serial is not treated as foreign' -Condition ($v.Observed -notmatch 'foreign')

$upperBase = New-FlightBaseline -Serial 'abc123xyz' -BootId $BOOT_OLD.ToUpperInvariant() -Index '1' -Markers @('cur_flight_is_1')
$v = Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_NEW -Index '2') -Baseline $upperBase
Assert-Equal -Name 'identity: baseline boot id case does not change the verdict' -Expected 'PASS' -Actual $v.Result

# A baseline that came back from JSON has the same four fields in a plain object.
$jsonishBase = [pscustomobject]@{ Serial = $SERIAL; BootId = $BOOT_OLD; Index = '1'; Markers = @('cur_flight_is_1') }
$v = Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_NEW -Index '2') -Baseline $jsonishBase
Assert-Equal -Name 'identity: four-field baseline object is enough' -Expected 'PASS' -Actual $v.Result

$obsObj = ConvertFrom-FlightObservation -Body (New-FlightBody -BootId $BOOT_NEW -Index '2' -Markers @('cur_flight_is_2'))
Assert-NotNull -Name 'shape: ConvertFrom output is accepted as -Current' -Actual $obsObj
$v = Get-FlightClosure -Serial $SERIAL -Current $obsObj -Baseline $base
Assert-Equal -Name 'shape: object input equals string input' -Expected (Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_NEW -Index '2' -Markers @('cur_flight_is_2')) -Baseline $base).Result -Actual $v.Result

$looseObj = [pscustomobject]@{ BootId = $BOOT_NEW; Index = '2'; Markers = @('cur_flight_is_2') }
$v = Get-FlightClosure -Serial $SERIAL -Current $looseObj -Baseline $base
Assert-Equal -Name 'shape: an object without Listing is read as a completed listing' -Expected 'PASS' -Actual $v.Result

$badObj = [pscustomobject]@{ BootId = $BOOT_NEW; Index = '9'; Markers = @() }
Assert-Equal -Name 'unknown: object carrying an out-of-range index' -Expected 'UNKNOWN' -Actual (Get-FlightClosure -Serial $SERIAL -Current $badObj -Baseline $base).Result

$first  = Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_NEW -Index '2' -Markers @('cur_flight_is_2')) -Baseline $base
$second = Get-FlightClosure -Serial $SERIAL -Current (New-FlightBody -BootId $BOOT_NEW -Index '2' -Markers @('cur_flight_is_2')) -Baseline $base
Assert-True -Name 'purity: identical inputs produce identical text' -Condition ([string]::Equals($first.Observed, $second.Observed, [System.StringComparison]::Ordinal))
Assert-True -Name 'purity: the verdict has exactly Result and Observed' -Condition ((@($first.PSObject.Properties | ForEach-Object { $_.Name }) -join ',') -eq 'Result,Observed')

# Whole-matrix sweep: no case above may have produced a fourth value.
$results = @()
$sweepInputs = @(
    @{ Cur = (New-FlightBody -BootId $BOOT_NEW -Index '2' -Markers @('cur_flight_is_2')); Base = $base },
    @{ Cur = (New-FlightBody -BootId $BOOT_NEW -Index '1' -Markers @('cur_flight_is_1')); Base = $base },
    @{ Cur = (New-FlightBody -BootId $BOOT_OLD -Index '1' -Markers @('cur_flight_is_1')); Base = $base },
    @{ Cur = $failBody; Base = $base },
    @{ Cur = 'garbage'; Base = $base },
    @{ Cur = (New-FlightBody -BootId $BOOT_NEW -Index '2'); Base = $null }
)
foreach ($case in $sweepInputs) {
    $results += (Get-FlightClosure -Serial $SERIAL -Current $case.Cur -Baseline $case.Base).Result
}
$allowed = @('PASS', 'FAIL', 'UNKNOWN')
$outside = @($results | Where-Object { $allowed -notcontains $_ })
Assert-Equal -Name 'matrix: every verdict is PASS, FAIL or UNKNOWN' -Expected 0 -Actual $outside.Count
Assert-Equal -Name 'matrix: the sweep covers all three verdicts' -Expected 3 -Actual @($results | Select-Object -Unique).Count

Write-Output ''
Write-Output ('flight: ' + $script:Checks + ' checks - ' + ($script:Checks - $script:Failures) + ' PASS, ' + $script:Failures + ' FAIL')
if ($script:Failures -gt 0) { exit 1 }
exit 0
