#!/usr/bin/env bash
# Is NEW stronger than BASE? Sequential test that stops as soon as the
# answer is statistically clear.
#   scripts/sprt.sh <new-binary> <base-binary> [tc] [elo0] [elo1]
set -euo pipefail
cd "$(dirname "$0")/.."
NEW=$1
BASE=$2
TC=${3:-8+0.08}
ELO0=${4:-0}
ELO1=${5:-5}
BOOK=${BOOK:-$HOME/.local/share/chess-tools/books/UHO_Lichess_4852_v1.epd}
CONC=${CONC:-16}
MAXROUNDS=${MAXROUNDS:-20000}

exec fastchess \
  -engine "cmd=$NEW" name=new -engine "cmd=$BASE" name=base \
  -each "tc=$TC" option.Hash=32 option.Threads=1 \
  -openings "file=$BOOK" format=epd order=random \
  -games 2 -rounds "$MAXROUNDS" -repeat \
  -sprt "elo0=$ELO0" "elo1=$ELO1" alpha=0.05 beta=0.05 \
  -concurrency "$CONC" -recover -ratinginterval 0
