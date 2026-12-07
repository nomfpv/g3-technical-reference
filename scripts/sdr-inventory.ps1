<#
.SYNOPSIS
    Read-only radio / SDR inventory of an attached DJI Goggles 3.

.DESCRIPTION
    Answers one question: what radio hardware is present in this headset, and is there a
    userspace path to raw received samples? It does not decode video and does not attempt
    any demodulation. It performs device READS only.

    Read-only contract:
      * adb verbs used: devices, version, shell. No push, no pull, no reboot, no root.
      * every device command is checked by Assert-ReadOnly before it is sent.
      * nothing is written, mounted, renamed or started on the device.

    Each step writes one named file into the capture directory and prints the path as it
    goes. The last step prints a summary table of candidate device nodes, candidate
    services, and one verdict line about whether a raw-sample interface was visible.

    Exit codes: 0 capture written, 1 refusal (no adb / no device / bad -Serial).

.PARAMETER Serial
    adb serial of the Goggles 3. Required when more than one device is attached.

.PARAMETER Out
    Capture directory. Default: target\sdr-capture\<UTC timestamp>. Relative paths resolve
    against the repository root. An existing non-empty directory gets a numeric suffix so a
    repeat run never overwrites an earlier capture.

.EXAMPLE
    pwsh -File scripts\sdr-inventory.ps1

.EXAMPLE
    pwsh -File scripts\sdr-inventory.ps1 -Serial 5A1B2C3D -Out target\sdr-capture\bench-2
#>
[CmdletBinding()]
param(
    [string]$Serial,
    [string]$Out
)

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$stamp = [DateTime]::UtcNow.ToString('yyyyMMddTHHmmssfffZ')

if ([string]::IsNullOrWhiteSpace($Out)) {
    $Out = Join-Path (Join-Path $root 'target') (Join-Path 'sdr-capture' $stamp)
}
elseif (-not [System.IO.Path]::IsPathRooted($Out)) {
    $Out = Join-Path $root $Out
}

# ---------------------------------------------------------------- preconditions

$adbFound = @(Get-Command adb -CommandType Application -ErrorAction SilentlyContinue)
if ($adbFound.Count -eq 0) {
    Write-Host 'REFUSED: adb was not found on PATH.'
    Write-Host 'Install Android platform-tools and retry. No device I/O was performed.'
    exit 1
}
$adb = $adbFound[0].Source

# adb writes progress and warnings to stderr. With $ErrorActionPreference = 'Stop' a
# redirected native stderr line becomes a terminating error, so every adb call runs under
# 'Continue' and the exit code is returned with the text instead.
function Invoke-Adb {
    param([string[]]$Arguments)
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    $script:adbExit = 0
    try {
        $text = (& $adb @Arguments 2>&1 | Out-String)
        $script:adbExit = $LASTEXITCODE
        if ($null -eq $script:adbExit) { $script:adbExit = 0 }
        return $text
    }
    catch {
        $script:adbExit = 1
        return ('adb invocation failed: {0}' -f $_.Exception.Message)
    }
    finally {
        $ErrorActionPreference = $previous
    }
}

function Get-AttachedDevices {
    $raw = Invoke-Adb -Arguments @('devices', '-l')
    $list = @()
    foreach ($line in ($raw -split "`r?`n")) {
        if ($line -match '^\s*(\S+)\s+(device|offline|unauthorized|recovery|sideload|bootloader)\b') {
            $list += [pscustomobject]@{ Serial = $matches[1]; State = $matches[2] }
        }
    }
    return , $list
}

$attached = Get-AttachedDevices
$ready = @($attached | Where-Object { $_.State -eq 'device' })

if ($ready.Count -eq 0) {
    Write-Host 'REFUSED: no adb device in state "device".'
    if ($attached.Count -gt 0) {
        $attached | ForEach-Object { Write-Host ("  {0}  {1}" -f $_.Serial, $_.State) }
        Write-Host 'Accept the USB debugging prompt on the headset, then retry.'
    }
    else {
        Write-Host 'Attach the Goggles 3 over USB, enable ADB, and retry.'
    }
    Write-Host 'No device I/O was performed.'
    exit 1
}

if ([string]::IsNullOrWhiteSpace($Serial)) {
    if ($ready.Count -gt 1) {
        Write-Host 'REFUSED: more than one device is attached. Pass -Serial.'
        $ready | ForEach-Object { Write-Host ("  {0}" -f $_.Serial) }
        exit 1
    }
    $Serial = $ready[0].Serial
}
elseif (-not ($ready | Where-Object { $_.Serial -eq $Serial })) {
    Write-Host ("REFUSED: -Serial {0} is not attached in state ""device""." -f $Serial)
    $ready | ForEach-Object { Write-Host ("  {0}" -f $_.Serial) }
    exit 1
}

# ---------------------------------------------------------------- capture directory

$outDir = $Out
$suffix = 2
while ((Test-Path -LiteralPath $outDir) -and @(Get-ChildItem -LiteralPath $outDir -Force -ErrorAction SilentlyContinue).Count -gt 0) {
    $outDir = '{0}-{1}' -f $Out, $suffix
    $suffix++
}
New-Item -ItemType Directory -Path $outDir -Force | Out-Null

Write-Host ("capture  {0}" -f $outDir)
Write-Host ("device   {0}" -f $Serial)

# ---------------------------------------------------------------- helpers

$written = New-Object System.Collections.ArrayList

function Write-Capture {
    param([string]$Name, [string]$Text)
    $path = Join-Path $outDir $Name
    Set-Content -LiteralPath $path -Value $Text -Encoding UTF8
    [void]$script:written.Add($path)
    Write-Host ("wrote    {0}" -f $path)
    return $path
}

# A device write is a bug in this script, not a runtime condition. Fail loudly if one is
# ever typed into a command string.
function Assert-ReadOnly {
    param([string]$Command, [string]$Step)
    $forbidden = @(
        '(?i)(^|[\s;|&(])(push|pull|reboot|shutdown|fastboot|sync|mkfs|format|wipe)(\s|$|;)'
        '(?i)(^|[\s;|&(])(rm|rmdir|mv|cp|dd|ln|touch|mkdir|chmod|chown|tee)(\s|$|;)'
        '(?i)(^|[\s;|&(])(mount|umount|insmod|rmmod|modprobe|setprop|setenforce|restorecon)(\s|$|;)'
        '(?i)(^|[\s;|&(])(kill|killall|pkill|stop|start|am|pm|cmd|service|svc|input|sendevent)(\s|$|;)'
        '(?i)(^|[\s;|&(])su(\s|$|;)'
        '(?i)>\s*(?!/dev/null)'
    )
    foreach ($pattern in $forbidden) {
        if ($Command -match $pattern) {
            throw ("{0}: refused a non-read-only device command (matched {1})" -f $Step, $pattern)
        }
    }
}

function Invoke-DeviceRead {
    param([string]$Step, [string]$Name, [string]$Command)
    Assert-ReadOnly -Command $Command -Step $Step
    $header = @(
        ('# step:  {0}' -f $Step)
        ('# utc:   {0}' -f ([DateTime]::UtcNow.ToString('o')))
        ('# serial:{0}' -f $Serial)
        ('# cmd:   adb -s {0} shell <see below>' -f $Serial)
        '#'
        $Command
        '# ---- output ----'
        ''
    ) -join "`n"
    $body = Invoke-Adb -Arguments @('-s', $Serial, 'shell', $Command)
    if ($script:adbExit -ne 0 -and [string]::IsNullOrWhiteSpace($body)) {
        $body = ('adb exited {0} with no output' -f $script:adbExit)
    }
    return (Write-Capture -Name $Name -Text ($header + $body))
}

# ---------------------------------------------------------------- step 0 · host side

$devicesText = (Invoke-Adb -Arguments @('version')) + "`n" + (Invoke-Adb -Arguments @('devices', '-l'))
Write-Capture -Name '00-devices.txt' -Text $devicesText | Out-Null

# ---------------------------------------------------------------- step 1 · identity

$cmdIdentity = @'
id -u; echo ---; id; echo ---; getprop ro.product.device; getprop ro.product.model; getprop ro.board.platform; getprop ro.hardware; getprop ro.product.board; getprop ro.build.version.release; getprop ro.build.version.incremental; getprop ro.build.display.id; getprop ro.build.fingerprint; echo ---; uname -a; echo ---; cat /proc/version; echo ---cpuinfo---; head -n 40 /proc/cpuinfo
'@
Invoke-DeviceRead -Step '1 identity and firmware' -Name '01-identity.txt' -Command $cmdIdentity | Out-Null

# ---------------------------------------------------------------- step 2 · radio props

$cmdProps = @'
getprop | grep -Ei 'radio|sdr|modem|antenna|tuner|dsp|spu|board|chip|hardware|platform|wifi|bluetooth|bt_|gnss|gps|rf'
'@
Invoke-DeviceRead -Step '2 getprop radio and board keys' -Name '02-getprop-radio.txt' -Command $cmdProps | Out-Null

# ---------------------------------------------------------------- step 3 · device map

$cmdProcDevices = @'
cat /proc/devices; echo ---misc---; cat /proc/misc 2>/dev/null
'@
Invoke-DeviceRead -Step '3 /proc/devices' -Name '03-proc-devices.txt' -Command $cmdProcDevices | Out-Null

# ---------------------------------------------------------------- step 4 · sysfs classes

$cmdSysClass = @'
ls -1 /sys/class 2>/dev/null; echo ---filtered---; ls -1 /sys/class 2>/dev/null | grep -Ei 'radio|v4l|video|i2c|spi|sound|dma|misc'; echo ---members---; for c in video4linux v4l2 radio misc i2c-adapter spidev sound dma dma_heap; do echo "--- /sys/class/$c"; ls -l /sys/class/$c 2>/dev/null; done
'@
Invoke-DeviceRead -Step '4 /sys/class filtered' -Name '04-sys-class.txt' -Command $cmdSysClass | Out-Null

# ---------------------------------------------------------------- step 5 · /dev

$cmdDev = @'
ls -l /dev; echo ---by-id---; ls -l /dev/block 2>/dev/null; echo ---char-named---; ls -l /dev | grep -Ei 'sdr|dsp|tuner|radio|v4l|video|i2c|spi|sound|dma|fm'
'@
Invoke-DeviceRead -Step '5 /dev listing' -Name '05-dev.txt' -Command $cmdDev | Out-Null

# ---------------------------------------------------------------- step 6 · modules

$cmdModules = @'
cat /proc/modules; echo ---vendor-modules---; ls -l /vendor/lib/modules /vendor/lib64/modules /lib/modules 2>/dev/null; echo ---module-names---; find /vendor/lib/modules -name '*.ko' 2>/dev/null | head -n 200
'@
Invoke-DeviceRead -Step '6 kernel modules' -Name '06-modules.txt' -Command $cmdModules | Out-Null

# ---------------------------------------------------------------- step 7 · dmesg

$cmdDmesg = @'
dmesg 2>/dev/null | grep -Ei 'radio|sdr|spu|dsp|fm|tuner'; echo ---dmesg-lines---; dmesg 2>/dev/null | wc -l
'@
Invoke-DeviceRead -Step '7 dmesg radio filter' -Name '07-dmesg-radio.txt' -Command $cmdDmesg | Out-Null

# ---------------------------------------------------------------- step 8 · processes

$cmdPs = @'
ps -A 2>/dev/null || ps; echo ---filtered---; ps -A 2>/dev/null | grep -Ei 'glasses|display|surface|radio|sdr|dsp|tuner|media|codec|rild|duss'
'@
Invoke-DeviceRead -Step '8 process list' -Name '08-ps.txt' -Command $cmdPs | Out-Null

# ---------------------------------------------------------------- step 9 · maps

$cmdMaps = @'
pids=$(ps -A -o PID,COMM 2>/dev/null | grep -Ei 'glasses|display|surface|radio|sdr|dsp|tuner|media|codec|duss' | awk '{print $1}')
[ -z "$pids" ] && pids=$(ps -A 2>/dev/null | grep -Ei 'glasses|display|surface|radio|sdr|dsp|tuner|media|codec|duss' | awk '{print $1}')
echo "pids=$pids"
for p in $pids; do
  echo "=== PID $p exe=$(readlink /proc/$p/exe) ==="
  cat /proc/$p/maps 2>/dev/null
done
'@
Invoke-DeviceRead -Step '9 maps of display and radio processes' -Name '09-maps.txt' -Command $cmdMaps | Out-Null

# ---------------------------------------------------------------- step 10 · vendor find

$cmdVendor = @'
TO=$(command -v timeout)
[ -z "$TO" ] && TO=$(command -v busybox)
if [ -n "$TO" ] && [ "$TO" != "$(command -v busybox)" ]; then
  $TO -s KILL 60 find /vendor \( -iname '*sdr*' -o -iname '*radio*' -o -iname '*dsp*' -o -iname '*tuner*' \) -print 2>/dev/null | head -n 400
else
  find /vendor \( -iname '*sdr*' -o -iname '*radio*' -o -iname '*dsp*' -o -iname '*tuner*' \) -print 2>/dev/null | head -n 400
fi
'@
Invoke-DeviceRead -Step '10 /vendor name sweep (bounded)' -Name '10-vendor-find.txt' -Command $cmdVendor | Out-Null

# ---------------------------------------------------------------- step 11 · selinux

$cmdSelinux = @'
getenforce; echo ---enforce-node---; cat /sys/fs/selinux/enforce 2>/dev/null; echo ---self-context---; cat /proc/self/attr/current 2>/dev/null; echo ---denials---; dmesg 2>/dev/null | grep -Ei 'avc|selinux|sepolicy|denied'
'@
Invoke-DeviceRead -Step '11 selinux state and denials' -Name '11-selinux.txt' -Command $cmdSelinux | Out-Null

# ---------------------------------------------------------------- step 12 · summary

$nodeKeywords = 'sdr|dsp|tuner|radio|v4l|video|spidev|i2c|sound|dma|fm'
$sampleKeywords = 'sdr|dsp|tuner|v4l|video|spidev|i2c'
$serviceKeywords = 'glasses|display|surface|radio|sdr|dsp|tuner|media|codec|duss|rild'

function Get-CaptureLines {
    param([string]$Name)
    $path = Join-Path $outDir $Name
    if (Test-Path -LiteralPath $path) {
        return @(Get-Content -LiteralPath $path -ErrorAction SilentlyContinue)
    }
    return @()
}

$candidates = New-Object System.Collections.ArrayList
$seen = @{}

function Add-Candidate {
    param([string]$Kind, [string]$Entry, [string]$Evidence)
    if ([string]::IsNullOrWhiteSpace($Entry)) { return }
    $key = ('{0}|{1}' -f $Kind, $Entry.ToLowerInvariant())
    if ($seen.ContainsKey($key)) { return }
    $seen[$key] = $true
    [void]$candidates.Add([pscustomobject]@{ Kind = $Kind; Entry = $Entry.Trim(); Evidence = $Evidence })
}

foreach ($line in (Get-CaptureLines '03-proc-devices.txt')) {
    if ($line -match '^\s*\d+\s+(\S.*?)\s*$' -and $matches[1] -match $nodeKeywords) {
        Add-Candidate -Kind 'node' -Entry $matches[1] -Evidence '03-proc-devices'
    }
}

foreach ($line in (Get-CaptureLines '04-sys-class.txt')) {
    if ($line -match '^[A-Za-z0-9_.-]+$' -and $line -match $nodeKeywords) {
        Add-Candidate -Kind 'node' -Entry ('/sys/class/{0}' -f $line) -Evidence '04-sys-class'
    }
}

foreach ($line in (Get-CaptureLines '05-dev.txt')) {
    if ($line -match $nodeKeywords -and $line -match '(^|\s)(crw|brw|-)|/dev/') {
        $name = @($line -split '\s+')[-1]
        if ($name -like '/dev/*' -or $line -match '^(crw|brw)') {
            Add-Candidate -Kind 'node' -Entry $name -Evidence '05-dev'
        }
    }
}

foreach ($line in (Get-CaptureLines '08-ps.txt')) {
    if ($line -match $serviceKeywords -and $line -notmatch '^(USER|PID)\b') {
        $name = @($line -split '\s+')[-1]
        if ($name -match '^[A-Za-z0-9_.:-]+$') {
            Add-Candidate -Kind 'service' -Entry $name -Evidence '08-ps'
        }
    }
}

$vendorHits = @(Get-CaptureLines '10-vendor-find.txt' | Where-Object { $_ -match '^/' })
$mapLines = @(Get-CaptureLines '09-maps.txt')

$nodes = @($candidates | Where-Object { $_.Kind -eq 'node' })
$services = @($candidates | Where-Object { $_.Kind -eq 'service' })
$sampleNodes = @($nodes | Where-Object { $_.Entry -match $sampleKeywords })

if ($sampleNodes.Count -gt 0) {
    $verdict = ('RAW-SAMPLE INTERFACE: CANDIDATE — {0} sample-shaped node(s) present ({1}); presence is not capability, the lane opens when one process reads non-zero samples with the link idle (D-plugin-platform §6a(b)).' -f $sampleNodes.Count, (($sampleNodes | ForEach-Object { $_.Entry }) -join ', '))
}
else {
    $verdict = 'RAW-SAMPLE INTERFACE: NOT VISIBLE — no sdr/dsp/tuner/v4l/spidev/i2c node appeared in /proc/devices, /sys/class or /dev on this pass; raw sample access stays UNKNOWN.'
}
if ($vendorHits.Count -gt 0) {
    $verdict = $verdict + (' Vendor artefacts matching sdr/radio/dsp/tuner: {0} (10-vendor-find.txt).' -f $vendorHits.Count)
}

$tableLines = @()
if ($candidates.Count -gt 0) {
    $tableLines = @($candidates | Sort-Object Kind, Entry |
        Format-Table -Property Kind, Entry, Evidence -AutoSize -Wrap |
        Out-String -Width 200) -split "`r?`n"
}
else {
    $tableLines = @('(no candidate nodes or services matched)')
}

$summary = @(
    ('SDR inventory summary · {0}' -f ([DateTime]::UtcNow.ToString('o')))
    ('serial:  {0}' -f $Serial)
    ('capture: {0}' -f $outDir)
    ''
    ('candidate device nodes: {0}' -f $nodes.Count)
    ('candidate services:     {0}' -f $services.Count)
    ('vendor artefacts:       {0}' -f $vendorHits.Count)
    ('map blocks captured:    {0}' -f @($mapLines | Where-Object { $_ -match '^=== PID ' }).Count)
    ''
    '--- table ---'
) + $tableLines + @(
    ''
    '--- verdict ---'
    $verdict
    ''
    '--- files ---'
) + @($written | ForEach-Object { Split-Path -Leaf $_ })

$summaryText = ($summary -join "`n")
Write-Capture -Name '12-summary.txt' -Text $summaryText | Out-Null

Write-Host ''
Write-Host '--- table ---'
$tableLines | ForEach-Object { Write-Host $_ }
Write-Host ''
Write-Host $verdict
Write-Host ''
Write-Host ("files written: {0}" -f $written.Count)

exit 0
