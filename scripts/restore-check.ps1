#requires -Version 5.1
<#
.SYNOPSIS
Checks the shipped restore script without executing it or contacting the headset.
.PARAMETER Path
Reads a different file for mutation testing. Defaults to the shipped restore.sh.
.PARAMETER Json
Emits the source path and seven assertion rows as one JSON document.
#>
[CmdletBinding()]
param([string]$Path, [switch]$Json)

$ErrorActionPreference = 'Stop'
if (-not $Path) {
    $Path = Join-Path $PSScriptRoot '..\reference\goggles-backend\integrations\toolya\restore.sh'
}

$sourceProblem = $null
try {
    $sourcePath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Path)
    $source = [IO.File]::ReadAllLines($sourcePath)
}
catch {
    $source = @()
    $sourceProblem = $_.Exception.Message
}

# The production script uses one shell statement per line. The quoted AWK program
# is tested by the offline harness. Keep shell comments and function definitions
# from standing in for executed commands.
$main = [Collections.Generic.List[object]]::new()
$body = @{}
$active = $null
$inAwk = $false
$quoteLine = $null
$recursiveLine = $null
$syntaxLine = $null
$lexemes = [regex]'\G(?:"(?:\\[^\r]|[^"\\\r])*"|''[^''\r]*''|\\[^\r]|[ \t]+|[^"''\\\r])'
for ($i = 0; $i -lt $source.Count; $i++) {
    $line = $source[$i]
    $lineNumber = $i + 1
    if ($inAwk) {
        if ($line.Trim() -ceq ''' "$1"') { $inAwk = $false }
        continue
    }
    if ($active -ceq 'read_record' -and $line.Trim().EndsWith(" '")) {
        $body[$active].Add($line.Trim())
        $inAwk = $true
        continue
    }
    $code = [Text.StringBuilder]::new()
    $end = 0
    $boundary = $true
    foreach ($piece in $lexemes.Matches($line)) {
        $token = $piece.Value
        if ($token -ceq '#' -and $boundary) {
            $end = $line.Length
            break
        }
        if ($token -ceq '$' -and -not $quoteLine -and $line -cne '$digests') {
            # Shell scalar assignments and the digest heredoc do not split words.
            $prefix = $line.Substring(0, $piece.Index).Trim()
            $suffix = $line.Substring($piece.Index)
            if ($prefix -cnotmatch '^\w+=$' -or $suffix -cnotmatch '^\$(?:\{[^}]+\}$|\()') {
                $quoteLine = $lineNumber
            }
        }
        $boundary = $token -match '^[ \t]+$' -or '();|&<>'.Contains($token)
        if ($token -match '^[ \t]+$') { $token = ' ' }
        [void]$code.Append($token)
        $end = $piece.Index + $piece.Length
    }
    if ($end -ne $line.Length -and -not $syntaxLine) { $syntaxLine = $lineNumber }
    $statement = $code.ToString().Trim()
    if (-not $statement) { continue }
    if (-not $recursiveLine -and $statement -cmatch '(?:^|[;&|{] )rm .*?(?:--recursive|-[A-Za-z]*[rR][A-Za-z]*)(?: |$)') {
        $recursiveLine = $lineNumber
    }

    if ($line -cmatch '^(\w+)\(\) \{$') {
        if ($active -or $main.Count -ne 10 -or $body.ContainsKey($Matches[1])) { $syntaxLine = $lineNumber }
        $active = $Matches[1]
        $body[$active] = [Collections.Generic.List[string]]::new()
    }
    elseif ($active -and $line -ceq '}') { $active = $null }
    elseif ($active) { $body[$active].Add($statement) }
    else { $main.Add([pscustomobject]@{ Line = $lineNumber; Code = $statement }) }
}
if ($active -or $inAwk) { $syntaxLine = $source.Count }

# Match the entire main flow with the paths, operands, and error handling intact.
# An extra command or branch can invalidate the order even if the calls still occur.
$flow = @'
set -u
DATA=/data
VENDOR=/vendor
ROOT=/data/.natartos_backup
TREE=/vendor/natartos
DISABLED=/data/.natartos_disabled
BOOTCOUNT=/data/.natartos_bootcount
LOADER=/vendor/natartos/natartos_loader.so
LAUNCHER=/vendor/natartos/inject.sh
MANIFEST=/vendor/natartos/manifest.json
txid=${1:-}
[ "$#" -eq 1 ] && [ -n "$txid" ] || refuse 'usage: natartos-restore.sh <txid>'
[ "${#txid}" -le 40 ] || refuse 'invalid transaction id'
case "$txid" in
tx-*-*) ;;
*) refuse 'invalid transaction id' ;;
esac
parts=${txid#tx-}
epoch=${parts%%-*}
sequence=${parts#*-}
case "$epoch" in
''|*[!0123456789]*) refuse 'invalid transaction id' ;;
esac
case "$sequence" in
''|*[!0123456789]*) refuse 'invalid transaction id' ;;
esac
[ "$(id -u)" = 0 ] || refuse 'needs root'
dir="$ROOT/$txid"
record="$dir/record.json"
is_dir "$DATA" && is_dir "$ROOT" && is_dir "$dir" && is_file "$record" ||
refuse 'unsafe backup path or missing record'
is_dir "$VENDOR" && { is_dir "$TREE" || is_absent "$TREE"; } ||
refuse 'unsafe vendor directory'
file_or_absent "$LOADER" && file_or_absent "$LAUNCHER" && file_or_absent "$MANIFEST" ||
refuse 'unsafe restore target'
file_or_absent "$DISABLED" && file_or_absent "${BOOTCOUNT}" || refuse 'unsafe flag or counter path'
digests=$(read_record "$record") || refuse 'unrecognized or unverified backup record'
IFS=' ' read -r loader_hash launcher_hash manifest_hash <<EOF || refuse 'missing item digests'
$digests
EOF
[ -n "$loader_hash" ] && [ -n "$launcher_hash" ] && [ -n "$manifest_hash" ] ||
refuse 'missing item digests'
stage="$ROOT/.restore-$$"
(umask 077; mkdir "$stage") || refuse 'could not create private staging directory'
trap 'cleanup_stage' 0
trap 'exit 3' HUP INT TERM
stage_one natartos_loader.so "$loader_hash" || refuse 'loader backup does not match the record'
stage_one inject.sh "$launcher_hash" || refuse 'launcher backup does not match the record'
stage_one manifest.json "$manifest_hash" || refuse 'manifest backup does not match the record'
arm_safe_mode || fail 'could not establish safe mode'
restore_one natartos_loader.so "$LOADER" 0644 "$loader_hash"
restore_one inject.sh "$LAUNCHER" 0755 "$launcher_hash"
restore_one manifest.json "$MANIFEST" 0644 "$manifest_hash"
verify_one natartos_loader.so "$LOADER" "$loader_hash"
verify_one inject.sh "$LAUNCHER" "$launcher_hash"
verify_one manifest.json "$MANIFEST" "$manifest_hash"
cleanup_stage || fail 'could not remove staging files'
trap - 0 HUP INT TERM
file_or_absent "$BOOTCOUNT" && printf '\000\000\000\000' > "$BOOTCOUNT" && sync ||
fail 'could not clear bootcount; safe mode remains on'
boot_bytes=$(od -An -v -tx1 "$BOOTCOUNT") || fail 'could not read back bootcount'
boot_hex=$(printf '%s' "$boot_bytes" | tr -d ' \n') || fail 'could not check bootcount'
[ "$boot_hex" = 00000000 ] || fail 'bootcount did not clear; safe mode remains on'
is_file "$DISABLED" || fail 'safe-mode flag is missing or unsafe'
if ! { rm -f "$DISABLED" && sync && is_absent "$DISABLED"; }; then
arm_safe_mode || fail 'flag removal failed and safe mode could not be re-established'
fail 'flag removal failed; safe mode was re-established'
fi
printf 'restore: complete, safe mode off\n'
exit 0
'@ -split '\r?\n'
for ($i = 0; -not $syntaxLine -and $i -lt [Math]::Max($flow.Count, $main.Count); $i++) {
    if ($i -ge $main.Count) { $syntaxLine = $source.Count; break }
    if ($i -ge $flow.Count -or $flow[$i] -cne $main[$i].Code) { $syntaxLine = $main[$i].Line }
}

function Find-Statement([string]$Pattern) {
    $main | Where-Object Code -cmatch $Pattern | Select-Object -First 1 -ExpandProperty Line
}

function Test-Body([string]$Name, [string[]]$Statements) {
    return ($body.ContainsKey($Name) -and ($body[$Name] -join "`n") -ceq ($Statements -join "`n"))
}

$arm = Test-Body arm_safe_mode 'file_or_absent "$DISABLED" && touch "$DISABLED" && sync && is_file "$DISABLED"'
$stage = Test-Body stage_one @(
    'file="$dir/$1"', 'if [ "$2" = absent ]; then', 'matches_record "$file" "$2"', 'else',
    'is_dir "$TREE" && is_file "$file" &&', 'cp "$file" "$stage/$1" && matches_record "$stage/$1" "$2"', 'fi'
)
$restore = Test-Body restore_one @(
    'file_or_absent "$2" || fail "unsafe target for $1"', 'if [ "$4" = absent ]; then',
    'rm -f "$2" || fail "remove $1 failed"', 'else',
    'cp -f "$stage/$1" "$2" && chmod "$3" "$2" || fail "write $1 failed"', 'fi',
    'sync || fail "sync after $1 failed"'
)
$verify = Test-Body verify_one @(
    'matches_record "$2" "$3" || fail "$1 does not match the record; safe mode remains on"',
    'printf ''VERIFY %s %s\n'' "$1" "$3"'
)
$match = Test-Body matches_record @(
    'if [ "$2" = absent ]; then', 'is_absent "$1"', 'else',
    'is_file "$1" || return 1', 'sum=$(sha256sum "$1") || return 1', '[ "${sum%% *}" = "$2" ]', 'fi'
)
$record = Test-Body read_record @(
    'size=$(wc -c < "$1") || return 1',
    'LC_ALL=C awk -v size="$size" -v tx="$txid" -v epoch="$epoch" -v tree="$TREE" -v dir="$dir" '''
)
$cleanup = Test-Body cleanup_stage @(
    'rm -f "$stage/natartos_loader.so" "$stage/inject.sh" "$stage/manifest.json" &&', 'rmdir "$stage"'
)
$refuse = Test-Body refuse @('printf ''restore: %s\n'' "$1" >&2', 'exit 2')
$fail = Test-Body fail @('printf ''restore: %s\n'' "$1" >&2', 'exit 3')
$paths = (Test-Body is_dir '[ ! -L "$1" ] && [ -d "$1" ] && [ -x "$1" ]') -and
    (Test-Body is_file '[ ! -L "$1" ] && [ -f "$1" ]') -and
    (Test-Body is_absent '[ ! -L "$1" ] && [ ! -e "$1" ]') -and
    (Test-Body file_or_absent 'is_file "$1" || is_absent "$1"')

function New-Assertion($Id, $Name, $Passed, $Line, $Detail) {
    if ($sourceProblem) {
        $Passed = $false
        $Detail = $sourceProblem
    }
    elseif (($syntaxLine -or $body.Count -ne 13 -or -not ($refuse -and $fail -and $cleanup)) -and
            $Id -cin @('a', 'b', 'c', 'd', 'g')) {
        $Passed = $false
        $Line = $syntaxLine
        $Detail = 'Unexpected shell statement or order in the standalone restore flow.'
    }
    [pscustomobject][ordered]@{
        id = $Id
        assertion = $Name
        result = if ($Passed) { 'PASS' } else { 'FAIL' }
        line = $Line
        detail = $Detail
    }
}

$checks = @(
    New-Assertion a 'Check every staged backup before setting the guard' ($record -and $arm -and $stage -and $match) (Find-Statement '^stage_one ') 'The stage and guard helpers must check every copy, absence, touch and sync.'
    New-Assertion b 'Loader, launcher, manifest write order' $restore (Find-Statement '^restore_one ') 'The write helper must check the copy or removal, chmod and sync.'
    New-Assertion c 'Verify all three against the record before zeroing the counter' ($verify -and $match) (Find-Statement '^verify_one ') 'The verify helper must compare live bytes or absence to the recorded value.'
    New-Assertion d 'Remove the flag after the verified counter write' $arm (Find-Statement '^if ! \{ rm ') 'A failed flag removal or final sync must attempt to re-arm the guard.'
    New-Assertion e 'Variables in command words and paths are quoted' (-not $quoteLine) $quoteLine 'Shell expansions outside scalar assignments and the digest heredoc must be quoted.'
    New-Assertion f 'No recursive delete' (-not $recursiveLine) $recursiveLine 'Recursive rm is forbidden.'
    New-Assertion g 'Validate transaction ID and paths before use' $paths (Find-Statement '^txid=') 'Check both numeric parts, path types, and symlinks, including dangling links.'
)
if ($Json) {
    [pscustomobject][ordered]@{ path = $Path; checks = $checks } | ConvertTo-Json -Depth 4
}
else {
    $checks | Format-Table result, line, assertion, detail -AutoSize -Wrap | Out-String -Width 140
}
if ($checks.result -contains 'FAIL') { exit 1 }
exit 0
