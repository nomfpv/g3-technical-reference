<#
.SYNOPSIS
    Row 9's flight-log closure evidence: one fixed read-only observation script, its
    parser, and a pure comparison against a saved baseline.

.DESCRIPTION
    scripts\preflight.ps1 row 9 (scripts\preflight.ps1:1243-1307) cannot report PASS. One
    attached read observes the ACTIVE side of docs\STORAGE-MAP.md section 5 and nothing
    more, because the transition that closes a log is the reboot that script never
    performs. Closing the gap needs two reads of the same evidence - one before the
    reboot, one after - compared by identity. This file is the half that touches no host:
    it knows how to read the evidence, how to parse it, and how to compare it. Saving the
    baseline to disk, and loading it back, is the caller's business.

    Three exports, no I/O of any kind:
      $FlightObservationScript        one fixed read-only shell script (cat + ls + printf)
      ConvertFrom-FlightObservation   body text -> $null, or BootId/Index/Markers/Listing
      Get-FlightClosure               pure: (serial, current, baseline) -> Result, Observed

    Sources, cited not re-derived:
      docs\STORAGE-MAP.md:168-172  what "closed" means: the flight in emmc_index stops
                                   being the active one, corroborated by cur_flight_is_<n>
      docs\STORAGE-MAP.md:180      the index with a matching marker is ACTIVE - untouchable
      docs\STORAGE-MAP.md:183      closed iff f2 != f, or cur_flight_is_<f> is gone
      docs\STORAGE-MAP.md:186      the vendor refuses an index outside 0..3
      scripts\preflight.ps1:199-227  the exit-marker wrapper the body arrives inside

    Two things this file refuses to fold together, because row 9's single read folds them:
      an EMPTY listing   - ls succeeded and listed nothing -> Markers = @(), Listing = EMPTY
      a FAILED listing   - ls failed, or the transport died -> ConvertFrom returns $null
    A missing cur_flight_is_<n> is only evidence when the listing that lacked it actually
    completed. That distinction is the whole point of the FLIGHT_LIST line and the
    FLIGHT_END terminator.

    Nothing here writes to the headset: the script is cat, ls and printf, it never reboots,
    it never deletes, and it never flashes or installs anything.

.PARAMETER Body
    ConvertFrom-FlightObservation: the text between the device's stdout start and the
    exit marker - normally Invoke-CheckedShell's .Body from scripts\preflight.ps1:214-227.

.PARAMETER Serial
    Get-FlightClosure: the host-side serial of the device this read came from.

.PARAMETER Current
    Get-FlightClosure: the post-reboot observation, as a body string or as an object
    already returned by ConvertFrom-FlightObservation.

.PARAMETER Baseline
    Get-FlightClosure: the saved pre-reboot observation. Identity is exactly four fields -
    Serial, BootId, Index, Markers - so a JSON round-trip through the host is lossless.

.EXAMPLE
    . .\scripts\preflight-flight.ps1
    $obs = ConvertFrom-FlightObservation -Body $probe.Body
    if ($null -eq $obs) { return }   # unreadable: no state guessed in either direction

.EXAMPLE
    $verdict = Get-FlightClosure -Serial $serial -Current $probe.Body -Baseline $saved
    $verdict.Result   # PASS / FAIL / UNKNOWN
    $verdict.Observed # one paragraph naming the evidence
#>

# kernel random.c: boot_id is a v4 UUID string, one per kernel boot. Checked strictly
# because it is the identity the closure proof rides on; anything else is unreadable.
$FlightBootIdPattern        = '^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$'
$FlightIndexPattern         = '^[0-3]$'                     # STORAGE-MAP.md:186
$FlightMarkerPattern        = '^cur_flight_is_(\d+)$'       # STORAGE-MAP.md:180
# A ceiling on the listing, so a pathological directory cannot turn into an unbounded
# read. /blackbox/system/sys_perf holds one directory and one marker per flight index,
# so a real listing is a handful of lines; past this the listing is graded failed rather
# than trusted in part. The same ceiling bounds the parser.
$FlightListingCeiling       = 64

# ---------------------------------------------------------------------------------
# The one observation script. Read-only: cat, ls and printf, nothing else.
#
# Structured lines, one fact per line, terminator last so a truncated transport is
# detectable by its absence:
#   FLIGHT_BOOT_ID=<uuid>    /proc/sys/kernel/random/boot_id, verbatim, may be empty
#   FLIGHT_INDEX=<n>         emmc_index, verbatim, may be empty
#   FLIGHT_LIST=OK           ls -1 succeeded and listed something
#   FLIGHT_LIST=EMPTY        ls -1 succeeded and listed nothing
#   FLIGHT_LIST=FAIL         ls -1 failed, or the listing is past the ceiling
#   FLIGHT_MARKER=<name>     one per exact cur_flight_is_<digits> name, only when OK
#   FLIGHT_END=1             the script reached its last line
#
# `if o=$(ls -1 ...)` is deliberate: the POSIX exit status of a bare assignment is the
# status of its command substitution, which is how an empty listing and a failed one stay
# distinguishable. The listing is captured once and parsed from the variable, so the
# marker lines are drawn from the same read that proved the listing succeeded.
# ---------------------------------------------------------------------------------
$FlightObservationScript = @'
d=/blackbox/system/sys_perf
printf 'FLIGHT_BOOT_ID=%s\n' "$(cat /proc/sys/kernel/random/boot_id 2>/dev/null)"
printf 'FLIGHT_INDEX=%s\n' "$(cat "$d/emmc_index" 2>/dev/null)"
if o=$(ls -1 "$d" 2>/dev/null); then
  if [ -z "$o" ]; then
    printf 'FLIGHT_LIST=EMPTY\n'
  else
    c=$(printf '%s\n' "$o" | wc -l | tr -d ' ')
    case "$c" in
      ''|*[!0-9]*) printf 'FLIGHT_LIST=FAIL\n' ;;
      *)
        if [ "$c" -le 64 ]; then
          printf 'FLIGHT_LIST=OK\n'
          printf '%s\n' "$o" | while IFS= read -r n; do
            case "$n" in
              cur_flight_is_*)
                r=${n#cur_flight_is_}
                case "$r" in
                  ''|*[!0-9]*) ;;
                  *) printf 'FLIGHT_MARKER=%s\n' "$n" ;;
                esac
                ;;
            esac
          done
        else
          printf 'FLIGHT_LIST=FAIL\n'
        fi
        ;;
    esac
  fi
else
  printf 'FLIGHT_LIST=FAIL\n'
fi
printf 'FLIGHT_END=1\n'
'@

# ---------------------------------------------------------------------------------
# Body -> observation object, or $null.
#
# $null is the only failure value, and it means "nothing was observed": malformed text,
# a failed listing, a partial transport (no FLIGHT_END), a boot id that is not a kernel
# boot id, an index outside 0..3, or a marker name that is not cur_flight_is_<digits>.
# A caller that gets $null may not infer the log's state in either direction.
# ---------------------------------------------------------------------------------
function ConvertFrom-FlightObservation {
    param(
        [AllowNull()]
        [AllowEmptyString()]
        [string]$Body
    )

    if ([string]::IsNullOrEmpty($Body)) { return $null }

    $bootId   = $null
    $index    = $null
    $list     = $null
    $ended    = $false
    $markers  = New-Object System.Collections.ArrayList
    $seenKeys = @{}
    $seenMark = @{}

    foreach ($line in ($Body -split "`r?`n")) {
        $trimmed = $line.Trim()
        if ($trimmed -eq '') { continue }
        # Every line is key=value. Anything else means the transport delivered text this
        # script did not write, and a payload that is not wholly ours proves nothing.
        if ($trimmed -notmatch '^([A-Z][A-Z_]*)=(.*)$') { return $null }
        $key   = $matches[1]
        $value = $matches[2].Trim()

        switch ($key) {
            'FLIGHT_BOOT_ID' {
                if ($seenKeys.ContainsKey($key)) { return $null }
                $seenKeys[$key] = $true
                $bootId = $value
            }
            'FLIGHT_INDEX' {
                if ($seenKeys.ContainsKey($key)) { return $null }
                $seenKeys[$key] = $true
                $index = $value
            }
            'FLIGHT_LIST' {
                if ($seenKeys.ContainsKey($key)) { return $null }
                $seenKeys[$key] = $true
                if ($value -ne 'OK' -and $value -ne 'EMPTY' -and $value -ne 'FAIL') { return $null }
                $list = $value
            }
            'FLIGHT_MARKER' {
                if ($value -notmatch $FlightMarkerPattern) { return $null }
                if ($markers.Count -ge $FlightListingCeiling) { return $null }
                if (-not $seenMark.ContainsKey($value)) {
                    $seenMark[$value] = $true
                    $null = $markers.Add($value)
                }
            }
            'FLIGHT_END' {
                if ($seenKeys.ContainsKey($key)) { return $null }
                $seenKeys[$key] = $true
                if ($value -ne '1') { return $null }
                $ended = $true
            }
            default { return $null }
        }
    }

    # A truncated transport cannot reach the terminator. This is the check that keeps a
    # half-delivered listing from reading as "the marker is gone".
    if (-not $ended) { return $null }
    if ($null -eq $list) { return $null }
    # A failed listing is an unreadable payload: it observed no marker set at all.
    if ($list -eq 'FAIL') { return $null }
    # Markers can only come from a listing that succeeded and had entries.
    if ($list -eq 'EMPTY' -and $markers.Count -gt 0) { return $null }
    if ($list -eq 'EMPTY' -and $seenMark.Count -gt 0) { return $null }

    if ($null -eq $bootId) { return $null }
    $bootId = $bootId.ToLowerInvariant()
    if ($bootId -notmatch $FlightBootIdPattern) { return $null }

    if ($null -eq $index) { return $null }
    if ($index -notmatch $FlightIndexPattern) { return $null }

    return [pscustomobject]@{
        BootId  = $bootId
        Index   = $index
        Markers = @($markers.ToArray())
        Listing = $list
        Raw     = $Body.Trim()
    }
}

# ---------------------------------------------------------------------------------
# Baseline identity. Returns $null when the saved object is a usable pre-reboot
# observation, or a reason string when it is not.
#
# Four fields only - Serial, BootId, Index, Markers - so the caller can persist it as
# JSON without this file owning any host path, format or lifecycle. The marker
# requirement is the non-obvious one: a baseline whose own marker was never observed
# never established that the flight was active, and a closure claim against it would be
# a guess dressed as evidence (STORAGE-MAP.md:180).
# ---------------------------------------------------------------------------------
function Test-FlightBaselineIdentity {
    param(
        [AllowNull()]
        [object]$Baseline
    )

    if ($null -eq $Baseline) { return 'no saved baseline' }

    $serial   = $Baseline.Serial
    $bootId   = $Baseline.BootId
    $index    = $Baseline.Index
    $rawMarks = $Baseline.Markers

    if ($null -eq $serial -or ([string]$serial).Trim() -eq '') { return 'baseline serial is missing' }
    if ($null -eq $bootId) { return 'baseline boot id is missing' }
    $bootIdText = ([string]$bootId).Trim().ToLowerInvariant()
    if ($bootIdText -notmatch $FlightBootIdPattern) { return ('baseline boot id [' + [string]$bootId + '] is not a kernel boot id') }
    if ($null -eq $index) { return 'baseline index is missing' }
    $indexText = ([string]$index).Trim()
    if ($indexText -notmatch $FlightIndexPattern) { return ('baseline index [' + [string]$index + '] is outside 0..3 (STORAGE-MAP.md:186)') }

    $markers = @()
    foreach ($m in @($rawMarks)) {
        if ($null -eq $m) { continue }
        $markers += ([string]$m).Trim()
    }
    foreach ($m in $markers) {
        if ($m -notmatch $FlightMarkerPattern) { return ('baseline marker [' + $m + '] is not an exact cur_flight_is_<n> name') }
    }
    $own = 'cur_flight_is_' + $indexText
    if ($markers -notcontains $own) {
        return ('baseline does not include marker ' + $own + ', so the flight it names was never observed active (STORAGE-MAP.md:180)')
    }

    return $null
}

# ---------------------------------------------------------------------------------
# Current input. Accepts the body text or an object ConvertFrom already produced, and
# normalises both to the same shape so the comparison below has one code path.
# ---------------------------------------------------------------------------------
function Get-FlightObservationInput {
    param(
        [AllowNull()]
        [object]$Current
    )

    if ($null -eq $Current) { return $null }
    if ($Current -is [string]) { return (ConvertFrom-FlightObservation -Body ([string]$Current)) }

    if ($null -eq $Current.BootId -or $null -eq $Current.Index) { return $null }
    $bootId = ([string]$Current.BootId).Trim().ToLowerInvariant()
    $index  = ([string]$Current.Index).Trim()
    if ($bootId -notmatch $FlightBootIdPattern) { return $null }
    if ($index -notmatch $FlightIndexPattern) { return $null }

    $markers = @()
    foreach ($m in @($Current.Markers)) {
        if ($null -eq $m) { continue }
        $name = ([string]$m).Trim()
        if ($name -notmatch $FlightMarkerPattern) { return $null }
        $markers += $name
    }

    # A caller-built object that carries no Listing is treated as a completed listing:
    # the empty-versus-failed split is decided by ConvertFrom, at the parse boundary.
    $listing = 'OK'
    if ($null -ne $Current.Listing) {
        $listing = ([string]$Current.Listing).Trim().ToUpperInvariant()
        if ($listing -ne 'OK' -and $listing -ne 'EMPTY') { return $null }
        if ($listing -eq 'EMPTY' -and $markers.Count -gt 0) { return $null }
    }

    return [pscustomobject]@{
        BootId  = $bootId
        Index   = $index
        Markers = $markers
        Listing = $listing
    }
}

function New-FlightVerdict {
    param(
        [string]$Result,
        [string]$Observed
    )
    return [pscustomobject]@{
        Result   = $Result
        Observed = $Observed
    }
}

# ---------------------------------------------------------------------------------
# The comparison. Pure: no adb, no file, no network, no clock. Same inputs, same text.
#
# PASS is reachable only with a valid baseline identity, a matching serial, two valid
# observations, two DIFFERENT kernel boot ids, and - across that boot - either the old
# index no longer being current or the old marker being gone (STORAGE-MAP.md:183 step 5).
# Everything else is UNKNOWN, except the one state the evidence positively refutes: a
# different boot in which the old index is still current AND its marker is still
# present, which is the log refusing to close (STORAGE-MAP.md:168-172).
#
# The PASS text describes the observed active log as protected, because that is the
# operationally important half: closure of the old flight is not permission to delete the
# new one, and this module performs no cleanup at all.
# ---------------------------------------------------------------------------------
function Get-FlightClosure {
    param(
        [Parameter(Mandatory = $true)]
        [AllowNull()]
        [AllowEmptyString()]
        [string]$Serial,

        [Parameter(Mandatory = $true)]
        [AllowNull()]
        [object]$Current,

        [Parameter(Mandatory = $true)]
        [AllowNull()]
        [object]$Baseline
    )

    $serialText = ''
    if ($null -ne $Serial) { $serialText = $Serial.Trim() }
    $noCleanup = 'This check deletes nothing, reboots nothing and performs no cleanup.'

    # 1. baseline identity
    $baselineProblem = Test-FlightBaselineIdentity -Baseline $Baseline
    if ($null -ne $baselineProblem) {
        return New-FlightVerdict -Result 'UNKNOWN' -Observed ($baselineProblem + ': closure cannot be shown without a saved pre-reboot read of emmc_index and the cur_flight_is_* markers (STORAGE-MAP.md:183), so the log''s state is not guessed in either direction. ' + $noCleanup)
    }
    $baseSerial = ([string]$Baseline.Serial).Trim()
    $baseBoot   = ([string]$Baseline.BootId).Trim().ToLowerInvariant()
    $baseIndex  = ([string]$Baseline.Index).Trim()

    # 2. the baseline must describe the device that was just read
    if ($serialText -eq '') {
        return New-FlightVerdict -Result 'UNKNOWN' -Observed ('no device serial was supplied, so the saved baseline for ' + $baseSerial + ' cannot be tied to this read (fail-closed). ' + $noCleanup)
    }
    if (-not [string]::Equals($serialText, $baseSerial, [System.StringComparison]::OrdinalIgnoreCase)) {
        return New-FlightVerdict -Result 'UNKNOWN' -Observed ('the saved baseline belongs to serial ' + $baseSerial + ' and this read is serial ' + $serialText + '; a foreign baseline proves nothing about this device, so closure is UNKNOWN. ' + $noCleanup)
    }

    # 3. the current read must be readable at all
    $now = Get-FlightObservationInput -Current $Current
    if ($null -eq $now) {
        return New-FlightVerdict -Result 'UNKNOWN' -Observed ('the post-reboot read is unreadable - malformed text, a non-0..3 index, a boot id that is not a kernel boot id, or a listing that failed or was cut short by the transport - so it observed no marker set and closure is UNKNOWN (STORAGE-MAP.md:183). ' + $noCleanup)
    }

    $nowMarkers = @($now.Markers)
    $nowOwn     = 'cur_flight_is_' + $now.Index
    $baseOwn    = 'cur_flight_is_' + $baseIndex
    $listingText = 'a completed listing of ' + [string]$nowMarkers.Count + ' marker(s)'
    if ($now.Listing -eq 'EMPTY') { $listingText = 'a completed listing with no entries at all' }
    $currentActive = ($nowMarkers -contains $nowOwn)

    # 4. one boot is not two: nothing about closure is observable inside a single boot
    if ($now.BootId -eq $baseBoot) {
        $activeWord = 'no cur_flight_is_' + $now.Index + ' marker'
        if ($currentActive) { $activeWord = 'marker cur_flight_is_' + $now.Index + ' present' }
        return New-FlightVerdict -Result 'UNKNOWN' -Observed ('the saved baseline and this read share kernel boot id ' + $baseBoot + ', so no boot boundary was crossed: emmc_index is ' + $now.Index + ' with ' + $activeWord + ', and "no longer being appended to" is only observable across the reboot this check never performs (STORAGE-MAP.md:170-172, :183 step 4-5). Closure is UNKNOWN, not assumed. ' + $noCleanup)
    }

    # 5. a different boot: the two conditions STORAGE-MAP.md:183 actually names
    $indexAdvanced = ($now.Index -ne $baseIndex)
    $markerGone    = (-not ($nowMarkers -contains $baseOwn))

    if ($indexAdvanced) {
        $protected = 'The newer active log (index ' + $now.Index + ') is the one emmc_index names now'
        if ($currentActive) {
            $protected = $protected + ' and its marker cur_flight_is_' + $now.Index + ' was observed, so it is still being appended to and stays protected and untouchable (STORAGE-MAP.md:180, DVR-PATH.md:105)'
        }
        else {
            $protected = $protected + ' and is left protected; the read did not disturb it'
        }
        $observed = ('kernel boot id changed ' + $baseBoot + ' -> ' + $now.BootId + ' and emmc_index advanced ' + $baseIndex + ' -> ' + $now.Index + ' over ' + $listingText + ': the flight the baseline named (index ' + $baseIndex + ') is no longer the current one, so it is closed per STORAGE-MAP.md:183 step 5. ' + $protected + '. ' + $noCleanup)
        return New-FlightVerdict -Result 'PASS' -Observed $observed
    }

    if ($markerGone) {
        $observed = ('kernel boot id changed ' + $baseBoot + ' -> ' + $now.BootId + ' while emmc_index stayed ' + $baseIndex + ', but marker ' + $baseOwn + ' is gone over ' + $listingText + ', which is the second half of the closure test at STORAGE-MAP.md:183 step 5; the flight the baseline named is therefore closed. The log index ' + $now.Index + ' now names is the active one and is left protected and untouched by this check, and the listing that lacked the marker is recorded as complete rather than as a failed read. ' + $noCleanup)
        return New-FlightVerdict -Result 'PASS' -Observed $observed
    }

    # Different boot, same index, marker still there: the vendor's mechanism did not fire.
    $observed = ('kernel boot id changed ' + $baseBoot + ' -> ' + $now.BootId + ' but emmc_index is still ' + $baseIndex + ' and ' + $baseOwn + ' is present over ' + $listingText + ': the flight the baseline named is provably the active one, so it did not close, and STORAGE-MAP.md:183 step 5 requires the index to advance or that marker to disappear. It stays untouchable and unsafe to delete (DVR-PATH.md:105). ' + $noCleanup)
    return New-FlightVerdict -Result 'FAIL' -Observed $observed
}
