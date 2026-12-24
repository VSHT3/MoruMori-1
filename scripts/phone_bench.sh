#!/usr/bin/env bash
# How the ARM file runs on an Android phone, without installing anything on it.
#   scripts/phone_bench.sh FILE [minutes of load, default 5]
# The phone, left alone meanwhile: Developer options, USB debugging on, unlocked, screen on. Needs
# adb. Every bench must give the node count of the release. The file goes to /data/local/tmp and is removed at the end.
set -euo pipefail
file=${1:?usage: scripts/phone_bench.sh FILE [minutes]}
minutes=${2:-5}
adb get-state >/dev/null || { echo "no phone: plug one in and allow USB debugging on its screen" >&2; exit 1; }
dir=/data/local/tmp/morumori-bench
trap 'adb shell rm -rf $dir' EXIT
adb shell mkdir -p $dir
adb push "$file" $dir/engine >/dev/null
adb shell "cat > $dir/run.sh" <<'PHONE'
cd "$1" || exit 1
load=$(($2 * 60))
chmod 755 engine
for p in ro.product.manufacturer ro.product.model ro.soc.manufacturer ro.soc.model ro.build.version.release; do
  echo "$p: $(getprop $p)"
done
echo "kernel: $(uname -r), page size $(getconf PAGE_SIZE)"
features=$(grep -m1 Features /proc/cpuinfo)
for f in asimddp i8mm sve; do
  case " $features " in *" $f "*) echo "$f: yes" ;; *) echo "$f: no" ;; esac
done
state() {
  echo "battery $(dumpsys battery | sed -n 's/^ *temperature: *//p') (tenths of a degree), load $(cut -d' ' -f1 /proc/loadavg)"
}
# The core the search is on (field 39 of the stat line of its thread, the
# newest one: the first only waits) and that core's clock.
core() {
  p=$(pidof engine | cut -d' ' -f1)
  t=$(ls /proc/$p/task 2>/dev/null | sort -n | tail -n 1)
  c=$(sed 's/.*) //' /proc/$p/task/$t/stat 2>/dev/null | cut -d' ' -f37)
  echo "on cpu$c at $(cat /sys/devices/system/cpu/cpu$c/cpufreq/scaling_cur_freq 2>/dev/null) kHz"
}
nps() { "$@" bench 13 | tail -n 1; }

echo; echo "== one core of each kind (part number, top speed in kHz)"
seen=" "
for c in $(ls -d /sys/devices/system/cpu/cpu[0-9]* | sed 's/.*cpu//' | sort -n); do
  part=$(sed -n "/^processor[[:space:]]*: $c\$/,/^\$/s/^CPU part[[:space:]]*: //p" /proc/cpuinfo)
  top=$(cat /sys/devices/system/cpu/cpu$c/cpufreq/cpuinfo_max_freq 2>/dev/null)
  kind="${part:-?}/${top:-?}"
  case "$seen" in *" $kind "*) continue ;; esac
  seen="$seen$kind "
  mask=$(printf %x $((1 << c)))
  for i in 1 2; do echo "cpu$c $kind: $(nps taskset $mask ./engine 2>&1)"; done
done

echo; echo "== one thread, the system chooses the core"
state
nps ./engine

echo; echo "== 10 seconds from the start position"
for set in "1 16" "1 256" "4 16" "4 256"; do
  threads=${set% *} hash=${set#* }
  info=$(printf 'setoption name Threads value %s\nsetoption name Hash value %s\nposition startpos\ngo movetime 10000\nwait\nquit\n' $threads $hash |
    ./engine | grep ' nps ' | tail -n 1)
  echo "Threads $threads, Hash $hash: $(echo "$info" | grep -oE '(depth|hashfull|nodes|nps) [0-9]+' | tr '\n' ' ')"
done

echo; echo "== $2 minutes of load, one thread"
start=$(date +%s) next=0
while now=$(($(date +%s) - start)); [ $now -lt $load ]; do
  nps ./engine > last &
  sleep 1
  where=$(core)
  wait
  [ $now -lt $next ] || { state; next=$((next + 30)); }
  echo "after $now s, $where: $(cat last)"
done
state
PHONE
adb shell sh $dir/run.sh $dir "$minutes"
