#!/bin/sh
# Checks an executable of the engine on any system with a plain shell:
#   sh scripts/anywhere.sh 'name for the table' path/to/MoruMori-1 [emulator ...]
# The bench must search as many positions as everywhere else, and a game over
# UCI with two threads must end in a move. Prints a line for the table in
# docs/platforms.md and keeps it in anywhere/. The expected count is the one in
# scripts/ccrl.py, which changes with the engine's play. BENCH: another one,
# DEPTH: a smaller bench, for slow emulators.
set -eu
bench=${BENCH:-$(sed -n 's/^BENCH = \([0-9]*\).*/\1/p' "$(dirname "$0")/ccrl.py")}
name=$1 exe=$2
shift 2
last=$("$@" "$exe" bench ${DEPTH:-} | sed -n '$p')
set -- "$last" "$@"
echo "$name: $last"
nodes=${last%% *}
speed=${last#* nodes }
speed=${speed%% *}
shift
if [ "$nodes" != "$bench" ]; then
    echo "$name: $nodes positions, expected $bench" >&2
    exit 1
fi
printf 'uci\nsetoption name Threads value 2\nsetoption name Hash value 32\nposition startpos moves e2e4\ngo depth 8\nwait\nquit\n' |
    "$@" "$exe" > anywhere.txt
grep '^bestmove [a-h][1-8][a-h][1-8]' anywhere.txt || { cat anywhere.txt; exit 1; }
rm anywhere.txt
size=$(($(wc -c < "$exe") / 100000))
mkdir -p anywhere
file=$(echo "$name" | tr -c 'a-zA-Z0-9\n' '-')
echo "| $name | $nodes | $speed | ${size%?}.${size#"${size%?}"} MB |" | tee "anywhere/$file.md"
