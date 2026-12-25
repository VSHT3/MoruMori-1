#!/usr/bin/env bash
# Screen search switches with one command, on any machine with Rust: builds
# the tune binary, then plays each switch against the same binary without it at
# fixed nodes (scripts/sprt.sh: SPRT 0 10, at most MAXROUNDS game pairs) and
# writes one line per switch. Needs fastchess in PATH, in engines/fastchess/ or
# in the folder that FASTCHESS names.
#
#   scripts/screen.sh                          every switch that is off
#   scripts/screen.sh f_a f_b                  these
#   scripts/screen.sh f_a+f_b rfp_margin=90    two switches together; a value
#   NODES=30000  MAXROUNDS=1000 (2,000 games)  CONC=<all cores>  AFFINITY=16-31
#
# Fixed-node games play identically on every machine, so results from
# different machines can be put side by side; the bench line at
# the top of the results file proves the build was the same. Fixed nodes do not
# see what a switch costs in speed: test one that changes it on the node clock
# (see scripts/sprt.sh).
# Results: data/screens/<UTC time>.txt; games: data/matches/. Both stay local.
set -euo pipefail
cd "$(dirname "$0")/.."
NODES=${NODES:-30000}
MAXROUNDS=${MAXROUNDS:-1000}
export CONC=${CONC:-$(getconf _NPROCESSORS_ONLN)}

[ -z "${FASTCHESS:-}" ] || PATH="$FASTCHESS:$PATH"
if ! command -v fastchess >/dev/null; then
  found=$(find engines/fastchess -type f -name fastchess 2>/dev/null | head -1 || true)
  [ -z "$found" ] || { chmod +x "$found"; PATH="$PWD/$(dirname "$found"):$PATH"; }
fi
command -v fastchess >/dev/null || {
  echo "fastchess is missing, the program that plays the games: https://github.com/Disservin/fastchess/releases" >&2
  echo "Unpack it into engines/fastchess/, or name its folder: export FASTCHESS=/path/to/folder" >&2
  exit 1
}
export PATH

cargo build --release --features tune --target-dir target/tune >&2
commit=$(git rev-parse --short HEAD 2>/dev/null || echo unknown)
mkdir -p engines data/screens
bin=engines/screen-$commit-tune
cp target/tune/release/MoruMori-1 "$bin"
bench=$("$bin" bench | tail -1)

if [ $# -eq 0 ]; then
  set -- $(printf 'uci\nquit\n' | "$bin" |
    sed -n 's/^option name \(f_[a-z_]*\) type spin default 0 .*/\1/p')
fi

out=data/screens/$(date -u +%Y%m%dT%H%M%SZ).txt
{
  echo "# $commit, $bench, $NODES nodes per move, at most $((2 * MAXROUNDS)) games each, $CONC at a time on $(uname -sm)"
} | tee "$out"
for spec in "$@"; do
  opts=""
  for part in $(echo "$spec" | tr '+' ' '); do
    case "$part" in
      *=*) opts="$opts option.$part" ;;
      *) opts="$opts option.$part=1" ;;
    esac
  done
  log=data/screens/$(date -u +%Y%m%dT%H%M%SZ)-$spec.log
  NODES=$NODES MAXROUNDS=$MAXROUNDS NEW_OPTS="$opts" scripts/sprt.sh "$bin" "$bin" > "$log" 2>&1 || true
  games=$(grep -E '^Games:' "$log" | tail -1 | sed -E 's/^Games: ([0-9]+).*/\1/')
  elo=$(grep -E '^Elo:' "$log" | tail -1 | sed -E 's/^Elo: ([-0-9.]+ \+\/- [0-9.]+).*/\1/')
  verdict=$(grep -o -E 'H[01] was accepted' "$log" | tail -1 || true)
  printf '%-28s %6s games  %-16s %s\n' "$spec" "${games:-0}" "${elo:-?}" "${verdict:-undecided}" | tee -a "$out"
done
rm -f config.json
