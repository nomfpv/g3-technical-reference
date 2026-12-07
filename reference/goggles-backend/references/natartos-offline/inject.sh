#!/system/bin/sh
# gogglesctl offline launcher for the unmodified natartos loader
# One launch, no respawn and no bootcount writes
set -eu
LOG=/data/local/tmp/natartos_inject.log
PIDFILE=/data/local/tmp/natartos_inject.pid
[ ! -L "$LOG" ] && [ ! -L "$PIDFILE" ]
if [ -f "$PIDFILE" ]; then
    OLD_PID=$(cat "$PIDFILE")
    case "$OLD_PID" in ''|*[!0-9]*) exit 1 ;; esac
    if [ -f "/proc/$OLD_PID/cmdline" ] && tr '\000' '\n' < "/proc/$OLD_PID/cmdline" | grep -Fx '/vendor/natartos/inject.sh' >/dev/null; then
        kill "$OLD_PID"
    fi
    rm -f "$PIDFILE"
fi
stop dji_glasses
sleep 1
PIDS=$(pidof dji_glasses 2>/dev/null || true)
case "$PIDS" in *[!0-9\ ]*) exit 1 ;; esac
if [ -n "$PIDS" ]; then kill $PIDS; fi
[ ! -e /data/.natartos_disabled ]
PRELOAD=/vendor/natartos/natartos_loader.so
for so in /vendor/natartos/mods/*.so; do
    [ -f "$so" ] || continue
    name=${so##*/}
    if [ -f "/vendor/natartos/enabled/$name" ]; then PRELOAD="$PRELOAD:$so"; fi
done
export LD_PRELOAD="$PRELOAD"
exec /system/bin/dji_glasses -g -f
