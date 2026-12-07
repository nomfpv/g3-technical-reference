#requires -Version 5.1
<#
.SYNOPSIS
Exercises the shipped recovery in a scratch directory with Git for Windows' shell and local fault shims.
#>
[CmdletBinding()]
param([string]$Shell = 'C:\Program Files\Git\bin\sh.exe')

$ErrorActionPreference = 'Stop'
$sourcePath = Join-Path $PSScriptRoot '..\reference\goggles-backend\integrations\toolya\restore.sh'
$source = [IO.File]::ReadAllText($sourcePath)
$assignment = '(?m)^(DATA|VENDOR|ROOT|TREE|DISABLED|BOOTCOUNT|LOADER|LAUNCHER|MANIFEST)=/(?=data(?:/|$)|vendor(?:/|$))'
if ([regex]::Matches($source, $assignment).Count -ne 9) {
    throw 'The production path declarations changed. Check the recovery fixture path mapping.'
}
$root = Join-Path ([IO.Path]::GetTempPath()) ('g3workbench-restore-' + [guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $root
$encoding = [Text.UTF8Encoding]::new($false)
$script = [regex]::Replace($source, $assignment, '$1=')
[IO.File]::WriteAllText((Join-Path $root 'restore.sh'), $script, $encoding)
$cases = @'
set -eu

tx=tx-1790000000-1
root=data/.natartos_backup
dir=$root/$tx
record=$dir/record.json
tree=vendor/natartos
flag=data/.natartos_disabled
counter=data/.natartos_bootcount
loader=natartos_loader.so
launcher=inject.sh
manifest=manifest.json
items="$loader $launcher $manifest"
export RESTORE_REAL_PATH="$PATH"
export MSYS=winsymlinks:sys
scratch="$PWD"
fixture_number=0

mkdir bin
cat > shim <<'EOF'
#!/bin/sh
set -eu
tool=${0##*/}
export PATH="$RESTORE_REAL_PATH"
case "$tool" in
    id) printf '0\n'; exit 0 ;;
    sync)
        if [ "$FAULT" = release_sync ] && [ ! -e data/.natartos_disabled ]; then
            exit 1
        fi
        if [ "$FAULT" = guard_sync ] ||
            { [ "$FAULT" = write_sync ] && [ "$(cat vendor/natartos/natartos_loader.so)" = "saved natartos_loader.so" ]; }; then
            exit 1
        fi
        exit 0
        ;;
    touch)
        printf 'touch\n' >> trace
        [ "$FAULT" != touch ] || exit 1
        if [ "$FAULT" = source_changed ]; then
            printf 'changed after validation' > data/.natartos_backup/tx-1790000000-1/natartos_loader.so
        fi
        ;;
    cp)
        if [ "$1" = -f ]; then
            printf 'write %s\n' "$3" >> trace
            [ "$FAULT" != copy ] || exit 1
            if [ "$FAULT" = post_write_corruption ] && [ "$3" = vendor/natartos/manifest.json ]; then
                cp "$@"
                printf 'corrupt loader' > vendor/natartos/natartos_loader.so
                exit 0
            fi
        fi
        ;;
    chmod)
        [ "$FAULT" != chmod ] || exit 1
        ;;
    rm)
        case "$2" in
            vendor/natartos/*)
                printf 'remove %s\n' "$2" >> trace
                [ "$FAULT" != remove_absent ] || exit 1
                ;;
            data/.natartos_disabled)
                printf 'release\n' >> trace
                [ "$FAULT" != release ] || exit 1
                ;;
        esac
        ;;
    od)
        [ "$FAULT" != counter_read ] || exit 1
        ;;
esac
exec "$tool" "$@"
EOF
for tool in id sync touch cp chmod rm od; do
    cp shim "bin/$tool"
    chmod +x "bin/$tool"
done

write_record() {
    # Mirror serde_json::to_vec, including field order and the unterminated line.
    printf '{"schema":1,"txid":"%s","kind":"platform.install","created_unix":1790000000,"items":[' "$tx"
    separator=
    for item in $items; do
        presence=false
        hash=
        if [ -f "$dir/$item" ]; then
            presence=true
            sum=$(sha256sum "$dir/$item")
            hash=${sum%% *}
        fi
        printf '%s{"name":"%s","device_path":"%s","backup_path":"%s","present":%s,"sha256":"%s","bytes":0}' \
            "$separator" "$item" "$tree/$item" "$dir/$item" "$presence" "$hash"
        separator=,
    done
    printf '],"mods":[{"path":"%s/mods/über[].so","sha256":"%s"}],"enabled":[],' "$tree" "$listed_hash"
    printf '"safe_flag":false,"bootcount":"07000000","manifest_sha256":"%s",' "$hash"
    printf '%s' '"version":"version \"quoted\" \\ \u0000 {\"verified\":true}",'
    printf '"intended":[{"device_path":"%s","sha256":"%s"}],"verified":true}' "$tree/$manifest" "$listed_hash"
}

fixture() {
    cd "$scratch"
    fixture_number=$((fixture_number + 1))
    mkdir "fixture-$fixture_number"
    cd "fixture-$fixture_number"
    mkdir -p "$dir" "$tree"
    printf '\007\000\000\000' > "$counter"
    : > trace
    for item in $items; do
        printf 'live %s' "$item" > "$tree/$item"
        printf 'saved %s' "$item" > "$dir/$item"
    done
    sum=$(sha256sum "$dir/$loader")
    listed_hash=${sum%% *}
    write_record > "$record"
}

die() {
    printf 'FAIL %s: %s\n' "$scenario" "$1" >&2
    cat run.out trace >&2
    exit 1
}

run() {
    expected=$1
    shift
    status=0
    PATH="$scratch/bin:$RESTORE_REAL_PATH" FAULT="${fault:-}" sh "$scratch/restore.sh" "$@" > run.out 2>&1 || status=$?
    [ "$status" -eq "$expected" ] || die "expected exit $expected, got $status"
}

counter_is() {
    [ "$(od -An -v -tx1 "$counter" | tr -d ' \n')" = "$1" ] || die "expected counter $1"
}

is_guarded() {
    [ -f "$flag" ] && [ ! -L "$flag" ] || die 'safe-mode flag is missing'
}

vendor_unwritten() {
    if grep -Eq '^(write|remove) ' trace; then die 'the live tree was written'; fi
}

staging_removed() {
    for staged in "$root"/.restore-*; do
        [ ! -e "$staged" ] || die 'staging directory was left behind'
    done
}

refusal() {
    run 2 "$@"
    [ ! -s trace ] || die 'live tree or safe-mode flag was touched before validation'
    counter_is 07000000
    staging_removed
}

replace_record() {
    LC_ALL=C sed "$1" "$record" > edited
    mv edited "$record"
}

scenario=success
fixture
run 0 "$tx"
for item in $items; do
    cmp "$dir/$item" "$tree/$item" || die "$item differs"
done
printf 'touch\nwrite %s\nwrite %s\nwrite %s\nrelease\n' "$tree/$loader" "$tree/$launcher" "$tree/$manifest" > expected.trace
cmp expected.trace trace || die 'guard, reference writes and release are out of order'
[ ! -e "$flag" ] || die 'flag remained after success'
counter_is 00000000
staging_removed

scenario=present_and_absent
fixture
rm "$dir/$launcher" "$dir/$manifest"
write_record > "$record"
run 0 "$tx"
cmp "$dir/$loader" "$tree/$loader" || die 'present loader differs'
[ ! -e "$tree/$launcher" ] && [ ! -e "$tree/$manifest" ] || die 'absent files were left installed'
counter_is 00000000

scenario=all_absent_without_tree
fixture
rm "$dir/$loader" "$dir/$launcher" "$dir/$manifest" "$tree/$loader" "$tree/$launcher" "$tree/$manifest"
rmdir "$tree"
write_record > "$record"
run 0 "$tx"
[ ! -e "$tree" ] && [ ! -e "$flag" ] || die 'first-install recovery left unexpected paths'
counter_is 00000000

scenario=invalid_txid
fixture
for bad in '' 'tx--1' 'tx-1-' 'tx-1-2-3' 'tx-a-1' 'tx-1-a' 'tx-1-../1' 'tx-1111111111111111111111111111111111111111111-1'; do
    refusal "$bad"
done
refusal
refusal "$tx" extra

scenario=invalid_record
for mutation in \
    's/"schema":1/"schema":2/' \
    's/"created_unix":1790000000/"created_unix":1790000001/' \
    's/"txid":"tx-1790000000-1"/"txid":"tx-1790000000-2"/' \
    's/,"verified":true}$/,"verified":false}/' \
    's/,"verified":true}$/,"verified":"true"}/' \
    's/,"verified":true}$/}/' \
    's/,"verified":true}$/,"verified":false,"verified":true}/' \
    's/"items":\[/"items":[{"name":"extra"},/' \
    's/"name":"inject.sh"/"name":"natartos_loader.so"/' \
    's/"present":true/"present":1/' \
    's/"bytes":0/"bytes":18446744073709551616/' \
    's/"sha256":"[0-9a-f]*"/"sha256":""/' \
    's/"sha256":"[0-9a-f]*"/"sha256":"short"/' \
    's/"device_path":"vendor/"device_path":"elsewhere/' \
    's/"backup_path":"data/"backup_path":"elsewhere/'
do
    fixture
    replace_record "$mutation"
    refusal "$tx"
done
fixture
printf '\000' >> "$record"
refusal "$tx"
fixture
printf '\n' >> "$record"
refusal "$tx"
fixture
invalid_utf8=$(printf '\377')
replace_record "s/\"version\":\"version /\"version\":\"$invalid_utf8/"
refusal "$tx"

scenario=bad_sources
fixture
printf 'corrupt final item' > "$dir/$manifest"
refusal "$tx"
fixture
rm "$dir/$launcher"
refusal "$tx"
fixture
rm "$dir/$launcher"
write_record > "$record"
printf 'unrecorded launcher' > "$dir/$launcher"
refusal "$tx"

scenario=unsafe_paths
for path in "$root" "$dir" "$record" "$dir/$loader" "$tree" "$tree/$loader"; do
    fixture
    mv "$path" "$path.real"
    ln -s "${path##*/}.real" "$path"
    [ -L "$path" ] || die "symlink fixture failed for $path"
    refusal "$tx"
done
fixture
ln -s missing "$flag"
[ -L "$flag" ] || die 'could not create dangling flag'
refusal "$tx"
fixture
mv "$counter" "$counter.real"
ln -s .natartos_bootcount.real "$counter"
[ -L "$counter" ] || die 'could not create counter symlink'
refusal "$tx"

scenario=source_changes_after_preflight
fixture
fault=source_changed run 0 "$tx"
[ "$(cat "$tree/$loader")" = "saved $loader" ] || die 'restore did not use validated snapshot'

for scenario in touch guard_sync copy chmod write_sync post_write_corruption; do
    fixture
    fault=$scenario run 3 "$tx"
    counter_is 07000000
    if [ "$scenario" = touch ] || [ "$scenario" = guard_sync ]; then vendor_unwritten; fi
    if [ "$scenario" != touch ]; then is_guarded; fi
    staging_removed
done

scenario=absent_removal_failure
fixture
rm "$dir/$loader"
write_record > "$record"
fault=remove_absent run 3 "$tx"
is_guarded
counter_is 07000000

for scenario in counter_read release release_sync; do
    fixture
    fault=$scenario run 3 "$tx"
    is_guarded
    counter_is 00000000
done

printf 'PASS restore success, malformed records, invalid paths, and recovery failures\n'
'@
[IO.File]::WriteAllText((Join-Path $root 'cases.sh'), ($cases -replace "\r\n", "\n") + [char]10, $encoding)

Push-Location -LiteralPath $root
try {
    & $Shell -n ./restore.sh
    if ($LASTEXITCODE -ne 0) { throw 'Shipped restore script failed shell syntax check.' }
    & $Shell ./cases.sh
    if ($LASTEXITCODE -ne 0) { throw 'Offline restore harness failed.' }
}
finally {
    Pop-Location
    $resolved = (Resolve-Path -LiteralPath $root).ProviderPath
    if ($resolved -ceq $root) { Remove-Item -LiteralPath $resolved -Recurse -Force }
}
