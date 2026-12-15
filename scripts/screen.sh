#!/usr/bin/env bash
# Screen search switches with one command, on any machine with Rust: builds
# the tune binary, fetches fastchess if it is missing, then plays each switch
# against the same binary without it at fixed nodes (scripts/sprt.sh: SPRT
# 0 10, at most MAXROUNDS game pairs) and writes one line per switch.
#
#   scripts/screen.sh                          every fixed-node switch that is off
#   scripts/screen.sh f_hindsight f_nmp_cut    these
#   scripts/screen.sh f_a+f_b rfp_margin=90    two switches together; a value
#   NODES=30000  MAXROUNDS=1000 (2,000 games)  CONC=<all cores>  AFFINITY=16-31
#
# Fixed-node games play identically on every machine, so results from rented
# machines, Nimue and the laptops can be put side by side; the bench line at
# the top of the results file proves the build was the same. Switches that
# change speed (f_threat_hist, f_qs_see), time (f_tm_fall) or only matter
# with several threads (f_smp_vote) are left out of the default list: test
# those on the node clock (see scripts/sprt.sh).
# Results: data/screens/<UTC time>.txt; games: data/matches/. Both stay local.
set -euo pipefail
cd "$(dirname "$0")/.."
NODES=${NODES:-30000}
MAXROUNDS=${MAXROUNDS:-1000}
export CONC=${CONC:-$(getconf _NPROCESSORS_ONLN)}

if ! command -v fastchess >/dev/null; then
  case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) asset=fastchess-linux-x86-64.tar ;;
    Linux-aarch64 | Linux-arm64) asset=fastchess-linux-arm64.tar ;;
    Darwin-arm64) asset=fastchess-mac-arm64.tar ;;
    Darwin-x86_64) asset=fastchess-mac-x86-64.tar ;;
    *) echo "no fastchess build for $(uname -sm); put fastchess on PATH" >&2; exit 1 ;;
  esac
  if ! find engines/fastchess -type f -name fastchess 2>/dev/null | grep -q .; then
    mkdir -p engines/fastchess
    curl -fsSL "https://github.com/Disservin/fastchess/releases/latest/download/$asset" | tar -x -C engines/fastchess
  fi
  found=$(find engines/fastchess -type f -name fastchess | head -1)
  chmod +x "$found"
  PATH="$PWD/$(dirname "$found"):$PATH"
  export PATH
fi

cargo build --release --features tune --target-dir target/tune >&2
commit=$(git rev-parse --short HEAD 2>/dev/null || echo unknown)
mkdir -p engines data/screens
bin=engines/screen-$commit-tune
cp target/tune/release/MoruMori-1 "$bin"
bench=$("$bin" bench | tail -1)

if [ $# -eq 0 ]; then
  set -- $(printf 'uci\nquit\n' | "$bin" |
    sed -n 's/^option name \(f_[a-z_]*\) type spin default 0 .*/\1/p' |
    grep -v -x -E 'f_threat_hist|f_qs_see|f_tm_fall|f_smp_vote')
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
