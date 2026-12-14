#!/usr/bin/env bash
# Estimate playing strength: a gauntlet against Stockfish limited to given
# Elo levels (Stockfish is used purely as a calibrated opponent).
#   scripts/elo.sh [engine] [tc] [games-per-level] [levels...]
set -euo pipefail
cd "$(dirname "$0")/.."
ENGINE=${1:-target/release/morgana}
TC=${2:-8+0.08}
GAMES=${3:-100}
shift $(( $# < 3 ? $# : 3 ))
LEVELS=("$@")
[ ${#LEVELS[@]} -eq 0 ] && LEVELS=(2200 2500 2800)
BOOK=${BOOK:-$HOME/.local/share/chess-tools/books/UHO_Lichess_4852_v1.epd}
CONC=${CONC:-16}

args=(-engine "cmd=$ENGINE" name=morgana)
for elo in "${LEVELS[@]}"; do
  args+=(-engine cmd=stockfish "name=sf$elo" option.UCI_LimitStrength=true "option.UCI_Elo=$elo")
done
exec fastchess "${args[@]}" \
  -each "tc=$TC" option.Hash=32 option.Threads=1 \
  -tournament gauntlet -seeds 1 \
  -openings "file=$BOOK" format=epd order=random \
  -games 2 -rounds $((GAMES / 2)) -repeat \
  -concurrency "$CONC" -recover -ratinginterval 0
