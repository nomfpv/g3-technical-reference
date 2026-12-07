[CmdletBinding()]
param(
    [switch]$Test,
    # Test seam only: point the preflight row at another implementation of the
    # same -Json contract. Defaults to scripts\preflight.ps1 next to this file.
    [string]$Preflight = ''
)

$ErrorActionPreference = 'Continue'

$cargo = Get-Command cargo -ErrorAction SilentlyContinue
if (-not $cargo) {
    Write-Host 'cargo not found on PATH'
    exit 1
}

$root = Join-Path -Path $PSScriptRoot -ChildPath '..'

$crates = @(
    [pscustomobject]@{ Name = 'goggles-ui';      Dir = 'reference\goggles-ui' }
    [pscustomobject]@{ Name = 'goggles-backend'; Dir = 'reference\goggles-backend' }
    [pscustomobject]@{ Name = 'configured-adb';  Dir = 'reference\goggles-backend\integrations\configured-adb' }
    [pscustomobject]@{ Name = 'g3ctl';        Dir = 'reference\transport-baseline' }
)

$steps = @('check')
if ($Test) { $steps += 'test' }

$start = Get-Date
$rows = @()

foreach ($crate in $crates) {
    $dir = [System.IO.Path]::GetFullPath((Join-Path -Path $root -ChildPath $crate.Dir))
    $row = [ordered]@{ Name = $crate.Name }
    foreach ($step in $steps) { $row[$step] = $false }

    if (-not (Test-Path -LiteralPath $dir -PathType Container)) {
        Write-Host ''
        Write-Host ("=== {0} :: missing directory {1} ===" -f $crate.Name, $dir)
        $rows += [pscustomobject]$row
        continue
    }

    Push-Location -LiteralPath $dir
    try {
        foreach ($step in $steps) {
            Write-Host ''
            Write-Host ("=== {0} :: cargo {1} --offline ===" -f $crate.Name, $step)
            # cargo may not touch LASTEXITCODE when it dies before spawning, so pin it
            $global:LASTEXITCODE = 0
            & $cargo.Source $step --offline
            $row[$step] = ($global:LASTEXITCODE -eq 0)
        }
    }
    finally {
        Pop-Location
    }

    $rows += [pscustomobject]$row
}

# --- C module workspace -------------------------------------------------
# Lives outside this repository. The row is informational for this run: an absent
# workspace or a workspace without tests is a skip, not a failure. `check` means
# every module built, `test` means every test binary exited 0.
$cModRoot = [System.IO.Path]::GetFullPath((Join-Path $root 'c-modules'))
$cModBuild = Join-Path -Path $cModRoot -ChildPath 'build.ps1'
$cModOut = Join-Path -Path $cModRoot -ChildPath 'out'

$cRow = [ordered]@{ Name = 'c-modules' }
$cRow['check'] = 'SKIP (absent)'
if ($Test) { $cRow['test'] = '-' }

if (-not (Test-Path -LiteralPath $cModRoot -PathType Container)) {
    Write-Host ''
    Write-Host ("=== c-modules :: SKIP (absent) {0} ===" -f $cModRoot)
}
elseif (-not (Test-Path -LiteralPath $cModBuild -PathType Leaf)) {
    # The workspace exists but cannot build itself: a real failure, not a skip.
    Write-Host ''
    Write-Host ("=== c-modules :: build.ps1 missing at {0} ===" -f $cModBuild)
    $cRow['check'] = $false
    if ($Test) { $cRow['test'] = $false }
}
else {
    # One directory deep is where modules live, and `-Depth 1` is exactly what
    # `run-tests.ps1` sweeps. The two must agree about which tests exist, so this
    # must not be a bare `-Recurse`: unbounded recursion also descends into `out\`,
    # where scratch copies and build artefacts live, and the module sweep never
    # sees those. The gate would then build and run a test the workspace does not
    # own, and go red for a file that is not part of the release.
    $cTests = @(Get-ChildItem -LiteralPath $cModRoot -Recurse -Depth 1 -Filter '*_test.c' -File -ErrorAction SilentlyContinue |
        Where-Object { $_.DirectoryName -ne $cModOut } |
        Sort-Object -Property FullName)

    if ($cTests.Count -eq 0) {
        Write-Host ''
        Write-Host '=== c-modules :: SKIP (no tests) ==='
        $cRow['check'] = 'SKIP (no tests)'
    }
    else {
        $allBuilt = $true
        $allRan = $true
        # Every module directory is on the include path, not just the one under test: a
        # module's public header is meant to be includable by a peer (`mod_badge/menu_art.h`
        # pulls in `font/atlas.h`), and the peer's own build does the same. `out` holds
        # binaries, never headers, so it is left off.
        $includeDirs = @(
            'include'
            Get-ChildItem -LiteralPath $cModRoot -Directory |
                Where-Object { $_.Name -ne 'out' } |
                Sort-Object -Property Name |
                ForEach-Object { $_.Name }
        ) | Select-Object -Unique
        foreach ($cTest in $cTests) {
            $stem = [System.IO.Path]::GetFileNameWithoutExtension($cTest.Name)
            $testDir = $cTest.Directory.FullName
            $testSrc = $cTest.FullName.Substring($cModRoot.Length).TrimStart('\', '/')
            $dirRel = $testDir.Substring($cModRoot.Length).TrimStart('\', '/')
            if ($dirRel -eq '') { $dirRel = '.' }
            # build.ps1 joins -Src/-Extra/-Include onto its own root, so everything
            # handed to it is relative to the workspace root.
            $siblings = @(Get-ChildItem -LiteralPath $testDir -Filter '*.c' -File |
                Where-Object { $_.Name -notlike '*_test.c' } |
                Sort-Object -Property Name |
                ForEach-Object { $_.FullName.Substring($cModRoot.Length).TrimStart('\', '/') })

            # A test that links modules outside its own directory declares them in its header
            # (`/* NT_TEST_DEPS: font/atlas.c pip/compositor.c color/color.c */`), the same
            # opt-in line `run-tests.ps1` reads. Without it the two sweeps disagree about which
            # tests are healthy, and this one is the release gate.
            $deps = @()
            foreach ($line in (Get-Content -LiteralPath $cTest.FullName -TotalCount 40)) {
                if ($line -match 'NT_TEST_DEPS:\s*([^*]+)') {
                    $deps += @($matches[1] -split '[\s,]+' | Where-Object { $_ -ne '' })
                }
            }
            $extraSrc = @(@($siblings) + @($deps) | Where-Object { $_ } | Select-Object -Unique)

            Write-Host ''
            Write-Host ("=== c-modules :: {0} :: build.ps1 -Name {1} -Host64 -Exe ===" -f $dirRel, $stem)
            # Spliced as an array rather than a comma-joined string: a single string
            # binds to [string[]] as one element and clang would be handed "a.c,b.c".
            $buildArgs = @{ Name = $stem; Src = $testSrc; Include = $includeDirs; Host64 = $true; Exe = $true }
            if ($extraSrc.Count -gt 0) { $buildArgs['Extra'] = $extraSrc }
            $built = $false
            try {
                $global:LASTEXITCODE = 0
                & $cModBuild @buildArgs
                $built = ($global:LASTEXITCODE -eq 0)
            }
            catch {
                Write-Host ("build failed: {0}" -f $_.Exception.Message)
                $built = $false
            }
            $exePath = Join-Path -Path $cModOut -ChildPath ("{0}.exe" -f $stem)
            if (-not $built -or -not (Test-Path -LiteralPath $exePath -PathType Leaf)) {
                $allBuilt = $false
                $allRan = $false
                continue
            }
            if (-not $Test) { continue }

            Write-Host ''
            Write-Host ("=== c-modules :: {0} :: out\{1}.exe ===" -f $dirRel, $stem)
            Push-Location -LiteralPath $cModOut
            try {
                $global:LASTEXITCODE = 0
                & $exePath
                if ($global:LASTEXITCODE -ne 0) { $allRan = $false }
            }
            finally {
                Pop-Location
            }
        }
        $cRow['check'] = $allBuilt
        if ($Test) { $cRow['test'] = $allRan }
    }
}

$rows += [pscustomobject]$cRow

# --- plugin SDK artefact -------------------------------------------------
# Read-only: scripts\verify-mod.ps1 validates the built hello_world.so against
# what the backend requires. The .so is only ever produced by the backend build,
# so an absent artefact is a skip — distinct from PASS and not a run failure.
# Any non-zero validator exit is a real failure and fails the run. -Test adds no
# work here: the validator is one read-only pass, so both columns carry the same
# verdict rather than leaving `test` looking unrun.
$pluginSo = [System.IO.Path]::GetFullPath((Join-Path -Path $root -ChildPath 'reference\goggles-backend\target\plugin-sdk\hello_world.so'))
$pluginJson = [System.IO.Path]::ChangeExtension($pluginSo, '.json')
$pluginBackend = [System.IO.Path]::GetFullPath((Join-Path -Path $root -ChildPath 'reference\goggles-backend\target\debug\gogglesctl-backend.exe'))
$verifyMod = [System.IO.Path]::GetFullPath((Join-Path -Path $PSScriptRoot -ChildPath 'verify-mod.ps1'))

$pRow = [ordered]@{ Name = 'plugin-sdk' }
$pRow['check'] = 'SKIP (not built)'
if ($Test) { $pRow['test'] = 'SKIP (not built)' }

if (-not (Test-Path -LiteralPath $pluginSo -PathType Leaf)) {
    Write-Host ''
    Write-Host ("=== plugin-sdk :: SKIP (not built) {0} ===" -f $pluginSo)
}
elseif (-not (Test-Path -LiteralPath $verifyMod -PathType Leaf)) {
    # The artefact exists but nothing can validate it: a real failure, not a skip.
    Write-Host ''
    Write-Host ("=== plugin-sdk :: verify-mod.ps1 missing at {0} ===" -f $verifyMod)
    $pRow['check'] = $false
    if ($Test) { $pRow['test'] = $false }
}
else {
    # -Json is a sidecar path here, not a switch: naming it turns the sidecar
    # into an enforced check instead of an INFO line, so a .so shipped without
    # its descriptor fails the row. -Backend is wired only when the debug
    # backend is present, and its absence is announced rather than hidden.
    $verifyArgs = @{ So = $pluginSo; Json = $pluginJson }
    if (Test-Path -LiteralPath $pluginBackend -PathType Leaf) {
        $verifyArgs['Backend'] = $pluginBackend
    }
    Write-Host ''
    Write-Host ("=== plugin-sdk :: verify-mod.ps1 -So {0} ===" -f $pluginSo)
    if (-not $verifyArgs.ContainsKey('Backend')) {
        Write-Host ("INFO  backend not built at {0}: backend plugin.validate checks skipped" -f $pluginBackend)
    }
    $verified = $false
    try {
        # verify-mod.ps1 is invoked with &, so its exit sets LASTEXITCODE instead
        # of ending this script; pin it first in case it dies before running.
        $global:LASTEXITCODE = 0
        & $verifyMod @verifyArgs
        $verified = ($global:LASTEXITCODE -eq 0)
    }
    catch {
        Write-Host ("verify-mod failed: {0}" -f $_.Exception.Message)
        $verified = $false
    }
    $pRow['check'] = $verified
    if ($Test) { $pRow['test'] = $verified }
}

$rows += [pscustomobject]$pRow

# --- payload integrity ----------------------------------------------------
# The install pipeline promises the device receives exactly the bytes the build
# shipped. scripts\payload-check.ps1 proves the hash chain the backend enforces -
# source -> manifest -> disk - and needs no device and no rebuild, so it runs on
# every invocation, with or without -Test. That is the point: integrity is not a
# test that exists only when someone remembers a flag. -Test adds no work, so
# both columns carry the same verdict rather than leaving `test` looking unrun.
$payloadScript = [System.IO.Path]::GetFullPath((Join-Path -Path $PSScriptRoot -ChildPath 'payload-check.ps1'))

$plRow = [ordered]@{ Name = 'payload' }
$plRow['check'] = $false
if ($Test) { $plRow['test'] = $false }

if (-not (Test-Path -LiteralPath $payloadScript -PathType Leaf)) {
    # Nothing can prove the chain. A missing checker is a failure, not a skip: a
    # gate that silently drops the row would report on a payload it never read.
    Write-Host ''
    Write-Host ("=== payload :: payload-check.ps1 missing at {0} ===" -f $payloadScript)
}
else {
    Write-Host ''
    Write-Host '=== payload :: payload-check.ps1 ==='
    $plOut = ''
    $plExit = 0
    try {
        # invoked with &, so its exit code lands in LASTEXITCODE instead of ending
        # this script; pin it first in case it dies before running.
        $global:LASTEXITCODE = 0
        $plOut = (@(& $payloadScript) -join "`n")
        $plExit = $global:LASTEXITCODE
    }
    catch {
        Write-Host ("payload-check failed: {0}" -f $_.Exception.Message)
        $plOut = ''
        $plExit = 1
    }
    if ($plOut.Trim() -ne '') { Write-Host $plOut }

    # The verdict is read from the checker's own summary line rather than from its
    # exit code, because it exits 0 for UNKNOWN and for PASS alike: UNKNOWN means
    # nothing was disproved, not that something passed. Only FAIL turns the row
    # red - the same rule the preflight row applies to DEVICE-ABSENT.
    $plVerdict = 'UNKNOWN'
    $plTail = [regex]::Match($plOut, '(?m)->\s*(PASS|FAIL|UNKNOWN)\s*$')
    if ($plTail.Success) { $plVerdict = $plTail.Groups[1].Value }
    if ($plExit -ne 0) { $plVerdict = 'FAIL' }

    # $true / $false render as PASS / FAIL and only $false fails the run; UNKNOWN
    # stays a sentence cell so it can never be mistaken for a pass or a failure.
    $plCell = 'UNKNOWN'
    if ($plVerdict -eq 'PASS') { $plCell = $true }
    elseif ($plVerdict -eq 'FAIL') { $plCell = $false }
    $plRow['check'] = $plCell
    if ($Test) { $plRow['test'] = $plCell }
    if ($plVerdict -ne 'PASS') {
        Write-Host ("payload: {0} (checker exit {1})" -f $plVerdict, $plExit)
    }
}

$rows += [pscustomobject]$plRow

# --- preflight (goggles 3 device gate) -----------------------------------
# scripts\preflight.ps1 asks nine device questions and cannot answer them without
# the headset attached, which is the normal state of most machines that run this
# gate. A non-answer must therefore not be coloured like a wrong answer: a gate
# that is red on every machine without the headset is a gate people learn to
# ignore, and an ignored gate fails open. Three verdicts, one of them fatal:
#   PASS          every row passed with the device attached
#   DEVICE-ABSENT any UNKNOWN rows and no real FAIL - nothing was disproved,
#                 nothing was asked either. Shown as its own cell so it is
#                 visible, but not fatal.
#   FAIL          a row actually failed, or preflight could not be read at all.
$preflightScript = if ($Preflight) {
    [System.IO.Path]::GetFullPath($Preflight)
}
else {
    [System.IO.Path]::GetFullPath((Join-Path -Path $PSScriptRoot -ChildPath 'preflight.ps1'))
}

$pfRow = [ordered]@{ Name = 'preflight' }
$pfRow['check'] = $false          # unreadable preflight is a failure, never a pass
if ($Test) { $pfRow['test'] = $false }

if (-not (Test-Path -LiteralPath $preflightScript -PathType Leaf)) {
    Write-Host ''
    Write-Host ("=== preflight :: preflight.ps1 missing at {0} ===" -f $preflightScript)
}
else {
    Write-Host ''
    Write-Host '=== preflight :: preflight.ps1 -Json ==='
    $pfRaw = ''
    $pfExit = 0
    $pfTrouble = $null
    try {
        # -Json is a real switch on preflight.ps1, and the verdict is read from the
        # document rather than from the exit code: preflight exits 1 for UNKNOWN as
        # well as for FAIL, and UNKNOWN is exactly what a headset-less room yields.
        $global:LASTEXITCODE = 0
        $pfRaw = (@(& $preflightScript -Json) -join "`n")
        $pfExit = $global:LASTEXITCODE
    }
    catch {
        $pfTrouble = $_.Exception.Message
    }

    $pfDoc = $null
    if (-not $pfTrouble -and $pfRaw.Trim() -ne '') {
        try { $pfDoc = $pfRaw | ConvertFrom-Json } catch { $pfDoc = $null }
    }

    if ($pfTrouble -or -not $pfDoc -or -not ($pfDoc.PSObject.Properties.Name -contains 'checks')) {
        # a binding error, a crash or an empty stdout is not a clean pass
        $why = if ($pfTrouble) { $pfTrouble } else { 'no JSON document on stdout' }
        Write-Host ("preflight unreadable (exit {0}): {1}" -f $pfExit, $why)
        $pfRow['check'] = $false
        if ($Test) { $pfRow['test'] = $false }
    }
    else {
        $pfChecks = @($pfDoc.checks)
        $pfFails = @($pfChecks | Where-Object { [string]$_.result -eq 'FAIL' })
        $pfUnknown = @($pfChecks | Where-Object { [string]$_.result -eq 'UNKNOWN' })
        $pfPass = @($pfChecks | Where-Object { [string]$_.result -eq 'PASS' })

        # Check 1 is the presence question, and with no headset attached it is the
        # only row preflight reports as FAIL ("no PnP node ... goggles not attached")
        # instead of UNKNOWN. That FAIL *is* the absence signal, so it is excused;
        # a FAIL on any other row - or an ambiguous presence FAIL - stays fatal.
        $presence = @($pfChecks | Where-Object { [string]$_.id -eq '1' } | Select-Object -First 1)
        $presenceAbsent = $false
        if ($presence.Count -eq 1) {
            $pResult = [string]$presence[0].result
            $pObserved = [string]$presence[0].observed
            if ($pResult -eq 'UNKNOWN') { $presenceAbsent = $true }
            elseif ($pResult -eq 'FAIL' -and $pObserved -match 'not attached') { $presenceAbsent = $true }
        }
        $pfRealFails = if ($presenceAbsent) {
            @($pfFails | Where-Object { [string]$_.id -ne '1' })
        }
        else { $pfFails }
        # SKIP (a waived -SkipSpace check) proves nothing was asked either
        $pfUnasked = @($pfChecks | Where-Object { @('PASS', 'FAIL') -notcontains [string]$_.result })

        if ($pfRealFails.Count -gt 0) {
            $verdict = $false
        }
        elseif ($pfUnknown.Count -gt 0 -or $pfUnasked.Count -gt 0 -or $presenceAbsent) {
            $verdict = 'DEVICE-ABSENT'
        }
        elseif ($pfPass.Count -eq $pfChecks.Count -and $pfChecks.Count -gt 0) {
            $verdict = $true
        }
        else {
            $verdict = $false
        }

        # Get-CellText is defined further down, next to the table; this row runs
        # before it, so the label is spelled out here.
        $pfLabel = if ($verdict -is [bool]) { if ($verdict) { 'PASS' } else { 'FAIL' } } else { [string]$verdict }
        Write-Host ("preflight: {0} rows - {1} PASS, {2} FAIL, {3} UNKNOWN, {4} waived -> {5}" -f `
                $pfChecks.Count, $pfPass.Count, $pfFails.Count, $pfUnknown.Count, ($pfUnasked.Count - $pfUnknown.Count), $pfLabel)
        if ($verdict -eq 'DEVICE-ABSENT') {
            Write-Host '            (device not attached: checks could not be asked; not a failure)'
        }
        foreach ($f in $pfRealFails) {
            Write-Host ("            row {0} {1}: {2}" -f $f.id, $f.check, $f.observed)
        }

        $pfRow['check'] = $verdict
        if ($Test) { $pfRow['test'] = $verdict }
    }
}

$rows += [pscustomobject]$pfRow

$columns = @('check')
if ($Test) { $columns += 'test' }

# a cell is $true/$false for a crate, or a sentence for crate-shaped rows that
# were skipped outright; only a boolean false fails the run
function Get-CellText {
    param([object]$Value)
    if ($null -eq $Value) { return '-' }
    if ($Value -is [bool]) { if ($Value) { return 'PASS' } else { return 'FAIL' } }
    return [string]$Value
}

# names decide the column width so the table stays aligned for any crate name
$nameWidth = 5
foreach ($r in $rows) {
    if ($r.Name.Length -gt $nameWidth) { $nameWidth = $r.Name.Length }
}

# 5 is the floor so the PASS/FAIL columns keep their existing width; a skip
# message widens its own column instead of shoving the next one out of line
$colWidth = @{}
foreach ($c in $columns) {
    $w = 5
    if ($c.Length -gt $w) { $w = $c.Length }
    foreach ($r in $rows) {
        $len = (Get-CellText -Value $r.$c).Length
        if ($len -gt $w) { $w = $len }
    }
    $colWidth[$c] = $w
}

$headerLine = ('{0,-' + $nameWidth + '}') -f 'crate'
$ruleLine = '-' * $nameWidth
foreach ($c in $columns) {
    $headerLine += '  ' + (('{0,-' + $colWidth[$c] + '}') -f $c)
    $ruleLine += '  ' + ('-' * $colWidth[$c])
}

$allPass = $true

Write-Host ''
Write-Host $headerLine
Write-Host $ruleLine

foreach ($r in $rows) {
    $line = ('{0,-' + $nameWidth + '}') -f $r.Name
    foreach ($c in $columns) {
        $cell = $r.$c
        if ($cell -is [bool] -and -not $cell) { $allPass = $false }
        $line += '  ' + (('{0,-' + $colWidth[$c] + '}') -f (Get-CellText -Value $cell))
    }
    Write-Host $line
}

$elapsed = (Get-Date) - $start
Write-Host ''
Write-Host ('elapsed {0:N1}s' -f $elapsed.TotalSeconds)

if ($allPass) { exit 0 }
exit 1
