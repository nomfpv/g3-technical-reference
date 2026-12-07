#!/system/bin/sh
# Standalone recovery for the compact schema-1 record written by backup.rs via Toolya.
# Run as root with the transaction ID. Keep install and recovery operations separate
# while restoring. The record is trusted backup metadata from the owner transaction.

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

refuse() {
    printf 'restore: %s\n' "$1" >&2
    exit 2
}

fail() {
    printf 'restore: %s\n' "$1" >&2
    exit 3
}

is_dir() {
    [ ! -L "$1" ] && [ -d "$1" ] && [ -x "$1" ]
}

is_file() {
    [ ! -L "$1" ] && [ -f "$1" ]
}

is_absent() {
    [ ! -L "$1" ] && [ ! -e "$1" ]
}

file_or_absent() {
    is_file "$1" || is_absent "$1"
}

# Match the serializer's exact schema and field order. Consume the entire record so
# duplicate keys, a nested verified flag, or trailing data cannot satisfy the gate.
# Only the three digests (or the explicit absent marker) leave the parser.
read_record() {
    size=$(wc -c < "$1") || return 1
    LC_ALL=C awk -v size="$size" -v tx="$txid" -v epoch="$epoch" -v tree="$TREE" -v dir="$dir" '
    function literal(value) {
        if (substr(rest, 1, length(value)) != value) exit 1
        rest = substr(rest, length(value) + 1)
    }
    function token(pattern,    value) {
        if (!match(rest, pattern)) exit 1
        value = substr(rest, 1, RLENGTH)
        rest = substr(rest, RLENGTH + 1)
        return value
    }
    function digest(    value) {
        value = token("^\"[0-9a-f]*\"")
        if (length(value) != 66) exit 1
        return substr(value, 2, 64)
    }
    function unsigned(    value) {
        value = token("^(0|[1-9][0-9]*)")
        if (length(value) > 20 || (length(value) == 20 && "n" value > "n18446744073709551615")) exit 1
        return value
    }
    function item(name,    present, hash) {
        literal("{\"name\":\"" name "\",\"device_path\":\"" tree "/" name "\",\"backup_path\":\"" dir "/" name "\",\"present\":")
        present = token("^(true|false)")
        literal(",\"sha256\":")
        if (present == "true") {
            hash = digest()
        } else {
            literal("\"\"")
            hash = "absent"
        }
        literal(",\"bytes\":")
        unsigned()
        literal("}")
        return hash
    }
    function listing(path_key) {
        literal("[")
        if (substr(rest, 1, 1) != "]") {
            while (1) {
                literal("{\"" path_key "\":")
                token(json_string)
                literal(",\"sha256\":")
                digest()
                literal("}")
                if (substr(rest, 1, 1) != ",") break
                literal(",")
            }
        }
        literal("]")
    }
    BEGIN {
        # JSON string characters in the C locale, including well-formed UTF-8.
        ascii = "[\040-\041\043-\132\136-\177]|[[]|[]]"
        tail = "[\200-\277]"
        utf8 = "[\302-\337]" tail "|\340[\240-\277]" tail
        utf8 = utf8 "|[\341-\354\356-\357]" tail tail "|\355[\200-\237]" tail
        utf8 = utf8 "|\360[\220-\277]" tail tail "|[\361-\363]" tail tail tail "|\364[\200-\217]" tail tail
        escape = "\\\\([\"\\\\/bfnrt]|u00[01][0-9a-fA-F])"
        json_string = "^\"(" ascii "|" utf8 "|" escape ")*\""
    }
    {
        if (NR != 1 || length($0) != size) exit 1
        rest = $0
        literal("{\"schema\":1,\"txid\":\"" tx "\",\"kind\":")
        token(json_string)
        literal(",\"created_unix\":")
        if ("n" unsigned() != "n" epoch) exit 1
        literal(",\"items\":[")
        loader = item("natartos_loader.so")
        literal(",")
        launcher = item("inject.sh")
        literal(",")
        manifest = item("manifest.json")
        literal("],\"mods\":")
        listing("path")
        literal(",\"enabled\":")
        listing("path")
        literal(",\"safe_flag\":")
        token("^(true|false)")
        literal(",\"bootcount\":")
        boot = token("^\"[0-9a-fA-F]*\"")
        if (length(boot) != 2 && length(boot) != 10) exit 1
        literal(",\"manifest_sha256\":\"" (manifest == "absent" ? "" : manifest) "\",\"version\":")
        token(json_string)
        literal(",\"intended\":")
        listing("device_path")
        literal(",\"verified\":true}")
        if (length(rest)) exit 1
        printf "%s %s %s\n", loader, launcher, manifest
    }
    END { if (NR != 1) exit 1 }
    ' "$1"
}

matches_record() {
    if [ "$2" = absent ]; then
        is_absent "$1"
    else
        is_file "$1" || return 1
        sum=$(sha256sum "$1") || return 1
        [ "${sum%% *}" = "$2" ]
    fi
}

stage_one() {
    file="$dir/$1"
    if [ "$2" = absent ]; then
        matches_record "$file" "$2"
    else
        is_dir "$TREE" && is_file "$file" &&
            cp "$file" "$stage/$1" && matches_record "$stage/$1" "$2"
    fi
}

cleanup_stage() {
    rm -f "$stage/natartos_loader.so" "$stage/inject.sh" "$stage/manifest.json" &&
        rmdir "$stage"
}

arm_safe_mode() {
    file_or_absent "$DISABLED" && touch "$DISABLED" && sync && is_file "$DISABLED"
}

restore_one() {
    file_or_absent "$2" || fail "unsafe target for $1"
    if [ "$4" = absent ]; then
        rm -f "$2" || fail "remove $1 failed"
    else
        cp -f "$stage/$1" "$2" && chmod "$3" "$2" || fail "write $1 failed"
    fi
    sync || fail "sync after $1 failed"
}

verify_one() {
    matches_record "$2" "$3" || fail "$1 does not match the record; safe mode remains on"
    printf 'VERIFY %s %s\n' "$1" "$3"
}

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

# Snapshot the bytes outside the live tree. Hash the snapshot so restore uses the
# same bytes that passed validation even if a backup file later becomes unreadable.
stage="$ROOT/.restore-$$"
(umask 077; mkdir "$stage") || refuse 'could not create private staging directory'
trap 'cleanup_stage' 0
trap 'exit 3' HUP INT TERM
stage_one natartos_loader.so "$loader_hash" || refuse 'loader backup does not match the record'
stage_one inject.sh "$launcher_hash" || refuse 'launcher backup does not match the record'
stage_one manifest.json "$manifest_hash" || refuse 'manifest backup does not match the record'

# Sync the guard, then write loader, launcher and manifest in that order. From
# this point a failure leaves the guard in place until the verified restore ends.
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
