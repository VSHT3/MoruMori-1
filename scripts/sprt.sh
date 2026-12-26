#!/usr/bin/env bash
# Is NEW stronger than BASE? Sequential test that stops as soon as the
# answer is statistically clear.
#   scripts/sprt.sh <new-binary> <base-binary> [tc] [elo0] [elo1]
# Engine options can be given through the environment, for instance to try a
# switch of a `--features tune` build against the same binary without it:
#   NEW_OPTS="option.f_qs_recapture=1" scripts/sprt.sh target/tune/release/MoruMori-1{,}
# NEW_OPTS, BASE_OPTS apply to one side, EACH_OPTS to both.
#
# The book is v4 unless OPENINGS says otherwise (scripts/openings.sh).
#
# Bounds are normalised Elo (fastchess model=normalized; on v4 two normalised
# Elo are about one ordinary Elo): 0 10 for a search change (the
# default, about 6,000 to 10,000 games), 0 20 for a network, -10 0 for a
# simplification. 0 5 needs 25,000 games or more.
#
# NODES=<n> plays with a fixed node budget per move instead of a clock:
# quicker, and unaffected by other load on the machine, but blind to any
# change in speed, so only for changes that cost or save no time per node.
# Fixed-node and node-clock games from the same opening repeat exactly, so
# then the book is played at most once: MAXROUNDS is capped at its number
# of lines.
#
# A node clock tests on the clock and is still immune to load: each side
# counts nodes / NodeTime as milliseconds, NodeTime being that build's own
# nodes per millisecond (bench on an idle machine). Give the real clock
# room with fastchess's timemargin, since the engine keeps its own clock:
#   NEW_OPTS="option.NodeTime=4400" BASE_OPTS="option.NodeTime=4600" \
#   EACH_OPTS="timemargin=60000" scripts/sprt.sh new base 10+0.1
#
# ADJUDICATE=0 plays every game to its end (default 1: Fishtest's rule, as in
# scripts/nets.sh: resign at 600 behind for three moves, draw from move 34
# after eight moves within 20).
# VARIANT=fischerandom plays Chess960; OPENINGS then has to name a file of
# such positions, for example one line for each start.
# AFFINITY=16-31 binds the games to those CPUs (fastchess -use-affinity).
# Default with NODES or a node clock: the line in data/affinity-nets if that
# file exists. Clock games want one kind of core only; give it explicitly.
set -euo pipefail
cd "$(dirname "$0")/.."
NEW=$1
BASE=$2
TC=${3:-8+0.08}
ELO0=${4:-0}
ELO1=${5:-10}
CONC=${CONC:-$(getconf _NPROCESSORS_ONLN)}
MAXROUNDS=${MAXROUNDS:-20000}

LIMIT="tc=$TC"
AFFINITY=${AFFINITY:-}
deterministic=
if [ -n "${NODES:-}" ]; then
  LIMIT="nodes=$NODES"
  deterministic=1
fi
case "${NEW_OPTS:-} ${BASE_OPTS:-} ${EACH_OPTS:-}" in *NodeTime=*) deterministic=1 ;; esac
if [ -n "$deterministic" ] && [ -z "$AFFINITY" ]; then
  AFFINITY=$(cat data/affinity-nets 2>/dev/null || true)
fi

mkdir -p data/matches
export OPENINGS=${OPENINGS:-v4}
BOOK=$(bash scripts/openings.sh "$NEW")
if [ -n "$deterministic" ]; then
  lines=$(grep -c . "$BOOK")
  if [ "$MAXROUNDS" -gt "$lines" ]; then MAXROUNDS=$lines; fi
fi
PGN="data/matches/$(date -u +%Y%m%dT%H%M%SZ)-$$-sprt.pgn"
COMMIT=$(git rev-parse --short HEAD 2>/dev/null || true)

extra=()
if [ "${ADJUDICATE:-1}" != 0 ]; then
  extra+=(-resign movecount=3 score=600 -draw movenumber=34 movecount=8 score=20)
fi
if [ -n "$AFFINITY" ]; then extra+=(-use-affinity "$AFFINITY"); fi
if [ -n "${VARIANT:-}" ]; then extra+=(-variant "$VARIANT"); fi

# shellcheck disable=SC2086  # the option lists are meant to be split into words
exec fastchess \
  -engine "cmd=$NEW" name=new ${NEW_OPTS:-} -engine "cmd=$BASE" name=base ${BASE_OPTS:-} \
  -each "$LIMIT" option.Hash=32 option.Threads=1 ${EACH_OPTS:-} \
  -openings "file=$BOOK" format=epd order=random \
  -games 2 -rounds "$MAXROUNDS" -repeat \
  -sprt "elo0=$ELO0" "elo1=$ELO1" alpha=0.05 beta=0.05 model=normalized \
  ${extra[@]+"${extra[@]}"} \
  -event "MoruMori-1 SPRT checkout=$COMMIT $LIMIT openings=$OPENINGS new=${NEW_OPTS:-} base=${BASE_OPTS:-}" \
  -pgnout "file=$PGN" append=true \
  -concurrency "$CONC" -recover -ratinginterval 0
