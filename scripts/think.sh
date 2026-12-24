#!/usr/bin/env bash
# On nimue: think.sh NAME BINARY PGN GAMES NODES HASH [SHADOW]: eight workers on cores 8 to 15.
set -u
cd ~/longthink
name=$1 bin=$2 pgn=$3 games=$4 nodes=$5 hash=$6
[ -n "${7:-}" ] && export LT_SHADOW=$7
per=$(( games / 8 ))
for w in 0 1 2 3 4 5 6 7; do
  taskset -c 8-15 nice -n 19 $bin think $pgn $(( w * per )) $per $nodes $hash > out/$name.$w.tmp &
done
wait
cat out/$name.?.tmp > out/$name.jsonl && rm out/$name.?.tmp
echo "$name done $(date +%T)"
