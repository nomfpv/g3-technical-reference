#!/system/bin/sh
# Run inside an existing device shell; capture stdout/stderr on the host.
# Read-only. Uses Android PATH applets; no fixed BusyBox installation path.
# Optional arguments: observed Core PID, observed plugin file path.

run() {
    printf '\n=== '
    printf '%s ' "$@"
    printf '\n'
    "$@"
    result=$?
    [ "$result" -eq 0 ] || printf '[command exited %s]\n' "$result" >&2
    return 0
}

for applet in id uname getprop getenforce cat tr grep readlink find ls df; do
    command -v "$applet" >/dev/null 2>&1 ||
        printf '[unavailable on PATH: %s]\n' "$applet" >&2
done

run id
run uname -a
run getenforce
for prop in ro.product.device ro.build.version.incremental ro.build.version.sdk \
    ro.product.cpu.abilist ro.product.cpu.abi ro.build.fingerprint ro.serialno \
    sys.usb.config persist.sys.usb.config service.adb.tcp.port; do
    run getprop "$prop"
done
run cat /proc/self/attr/current
run cat /proc/sys/kernel/random/boot_id
run cat /proc/mounts
run cat /proc/partitions
run df -h

for p in /proc/[0-9]*; do
    [ -d "$p" ] || continue
    printf '\n=== process %s\n' "${p#/proc/}"
    tr '\000' ' ' < "$p/cmdline"
    printf '\n'
    run grep -E '^(Name|PPid|Uid|Gid|CapEff):' "$p/status"
    run readlink "$p/exe"
done

for root in /data /blackbox /system /vendor /odm /product; do
    [ -d "$root" ] || continue
    run find "$root" -xdev -maxdepth 6 \
        \( -iname '*g3*' -o -iname '*plugin*' -o -name manifest.json \)
done
for f in /init.rc /init.*.rc; do
    [ -f "$f" ] || continue
    run grep -n -i -E 'import|g3|sys_perf|upgrade' "$f"
done
for root in /system/etc/init /vendor/etc/init /odm/etc/init; do
    [ -d "$root" ] || continue
    run grep -r -n -i -E 'g3|sys_perf|upgrade' "$root"
done

if [ "$#" -ge 1 ]; then
    case "$1" in
        ''|*[!0-9]*) printf 'Core PID must be numeric\n' >&2; exit 2 ;;
    esac
    run cat "/proc/$1/maps"
    run cat "/proc/$1/status"
    run cat "/proc/$1/attr/current"
    run ls -l "/proc/$1/fd"
fi
if [ "$#" -ge 2 ]; then
    case "$2" in
        /*) ;;
        *) printf 'Plugin path must be absolute\n' >&2; exit 2 ;;
    esac
    run ls -l "$2"
    run sha256sum "$2"
    run od -An -tx1 -N 64 "$2"
fi
