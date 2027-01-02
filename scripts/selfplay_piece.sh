#!/usr/bin/env bash
# One piece of self-play on a machine that is ours for a few hours: checks the
# build, plays for MINUTES on all processors, ends cleanly, checks its files.
#
#   scripts/selfplay_piece.sh ENGINE BENCH NAME MINUTES OUT [datagen options...]
#
# Writes OUT/NAME-<UTC time>.bin and .bin.moves, with `lines` also .bin.starts,
# .bin.note (build, network, options, seed), OUT/SHA256SUMS and OUT/piece.json.
# The files are the same kind as those of our own machines, so the options must
# be the generation's line word for word, `moves` included. REF: the commit built.
set -euo pipefail
[ $# -ge 6 ] || { sed -n '2,10p' "$0"; exit 2; }
engine=$(readlink -f "$1") bench=$2 name=$3 minutes=$4 out=$5
shift 5
check=$(dirname "$(readlink -f "$0")")/selfplay_check.py
[[ $name =~ ^[a-z0-9][a-z0-9-]*$ ]] || { echo "NAME: small letters, digits, hyphens"; exit 2; }
[[ $minutes =~ ^[1-9][0-9]*$ ]] || { echo "MINUTES must be a positive integer"; exit 2; }
[[ " $* " == *" moves "* ]] || { echo "the options must hold \`moves\`"; exit 2; }
got=$("$engine" bench 2> /dev/null | tail -1 | cut -d' ' -f1)
[ "$got" = "$bench" ] || { echo "bench $got, expected $bench: nothing is played"; exit 1; }
mkdir -p "$out" && cd "$out"
file=$name-$(date -u +%Y%m%dT%H%M%SZ).bin
start=$(date +%s)
"$engine" datagen "$file" threads "$(nproc)" "$@" > datagen.log 2>&1 &
pid=$!
# datagen ends after the games in progress once this file appears. A run that
# ends by itself before its time has failed.
while kill -0 $pid 2> /dev/null && [ $(($(date +%s) - start)) -lt $((minutes * 60)) ]; do sleep 5; done
kill -0 $pid 2> /dev/null || { tail -5 datagen.log; echo "datagen ended before its time"; exit 1; }
touch "$file.stop"
wait $pid
seconds=$(($(date +%s) - start)) rows=$(($(stat -c %s "$file") / 32))
[ "$(stat -c %s "$file")" = $((rows * 32)) ] && [ "$(stat -c %s "$file.moves")" = $((rows * 2)) ] && [ $rows -gt 0 ] ||
  { echo "rows and moves do not fit"; exit 1; }
python3 "$check" "$file"
rm -rf data # the journal of games, of no use here
net=$(dirname "$engine")/../../nets/MoruMori-1.nnue
printf 'build: %s, bench %s\nnetwork: %s\noptions: %s\nmachine: GitHub, %s threads\nrows: %d\n' \
  "${REF:-not said}" "$bench" "$(sha256sum < "$net" | cut -c1-16)" "$*" "$(nproc)" $rows > "$file.note"
sha256sum "$file" "$file".* > SHA256SUMS
printf '{"file": "%s", "rows": %d, "seconds": %d, "threads": %d, "bench": %d, "cpu": "%s", "options": "%s"}\n' \
  "$file" $rows $seconds "$(nproc)" "$bench" "$(sed -n 's/^model name[^:]*: //p' /proc/cpuinfo | head -1)" "$*" | tee piece.json
tail -3 datagen.log
