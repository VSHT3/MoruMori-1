#!/usr/bin/env bash
# Is NEW stronger than BASE? Sequential test that stops as soon as the
# answer is statistically clear.
#   scripts/sprt.sh <new-binary> <base-binary> [tc] [elo0] [elo1]
# Engine options can be given through the environment, for instance to try a
# switch of a `--features tune` build against the same binary without it:
#   NEW_OPTS="option.f_pawn_hist=1" scripts/sprt.sh target/tune/release/morgana{,}
# NEW_OPTS, BASE_OPTS apply to one side, EACH_OPTS to both.
# NODES=<n> plays with a fixed node budget per move instead of a clock:
# quicker, and unaffected by other load on the machine, but blind to any
# change in speed, so only for changes that cost or save no time per node.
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
LIMIT="tc=$TC"
if [ -n "${NODES:-}" ]; then LIMIT="nodes=$NODES"; fi

# shellcheck disable=SC2086  # the option lists are meant to be split into words
exec fastchess \
  -engine "cmd=$NEW" name=new ${NEW_OPTS:-} -engine "cmd=$BASE" name=base ${BASE_OPTS:-} \
  -each "$LIMIT" option.Hash=32 option.Threads=1 ${EACH_OPTS:-} \
  -openings "file=$BOOK" format=epd order=random \
  -games 2 -rounds "$MAXROUNDS" -repeat \
  -sprt "elo0=$ELO0" "elo1=$ELO1" alpha=0.05 beta=0.05 \
  -concurrency "$CONC" -recover -ratinginterval 0
