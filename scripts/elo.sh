#!/usr/bin/env bash
# Compare a candidate with a frozen copy of our own hand-evaluated engine.
#   scripts/elo.sh [engine] [tc] [games]
#   default: target/release/MoruMori-1 1+0.01 100; CONC=<games at once>
set -euo pipefail
cd "$(dirname "$0")/.."
ENGINE=${1:-target/release/MoruMori-1}
TC=${2:-1+0.01}
GAMES=${3:-100}
CONC=${CONC:-$(getconf _NPROCESSORS_ONLN)}
if (( GAMES < 2 || GAMES % 2 )); then echo 'Use an even number of games (paired colors).' >&2; exit 2; fi
mkdir -p data/matches
BOOK=$(bash scripts/openings.sh "$ENGINE")
# Build the same project revision on both machines, regardless of current HEAD.
# REV is the baseline's name in every record made so far. The commit it was
# taken from has had another ID since the history was rewritten on
# 2026-12-14, so the source is fetched through a tag instead.
REV=5c6ce1e
BASE=data/MoruMori-base-$REV
if [[ ! -x $BASE ]]; then
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  git archive "baseline-$REV" Cargo.toml Cargo.lock build.rs src .cargo | tar -x -C "$tmp"
  (cd "$tmp" && cargo build --release --locked --offline)
  mv "$tmp/target/release/morgana" "$BASE"
  rm -rf "$tmp"
  trap - EXIT
fi
PGN="data/matches/$(date -u +%Y%m%dT%H%M%SZ)-$$-baseline.pgn"
COMMIT=$(git rev-parse --short HEAD)
exec fastchess \
  -engine "cmd=$ENGINE" name=MoruMori-1 \
  -engine "cmd=$BASE" name=MoruMori-base 'option.EvalFile=<none>' \
  -each "tc=$TC" option.Hash=32 option.Threads=1 \
  -openings "file=$BOOK" format=epd order=random \
  -games 2 -rounds $((GAMES / 2)) -repeat \
  -event "MoruMori-1 Baseline checkout=$COMMIT base=$REV" -pgnout "file=$PGN" append=true \
  -concurrency "$CONC" -recover -ratinginterval 0
