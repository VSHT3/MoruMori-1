#!/usr/bin/env bash
# The self-improvement loop: generate, train, test, promote, repeat.
#
#   scripts/loop.sh start HH:MM    start both halves detached; they wind down at HH:MM
#   scripts/loop.sh status         rounds so far, what is running, disk left
#   scripts/loop.sh stop           end after the games and the round in progress
#
# Two processes that never wait for each other:
#
#   The generator plays self-play games with the best network so far, in
#   segments of SEGMENT positions under data/loop/. The node budget per
#   position alternates through BUDGETS from one segment to the next, so the
#   data of one run can also answer which budget is worth more.
#
#   The trainer takes the BASE files, every finished segment and any .bin
#   files placed in data/farm/ (self-play from other machines), trains a network on all
#   of it, and plays it at fixed nodes against the best network (to decide)
#   and against the network the run started from (to draw the curve). Fixed
#   nodes do not care that the generator is using every core. A network that
#   scores more than PROMOTE Elo over the best one becomes the best one, and
#   the next segment is generated with it.
#
# Everything is bounded: by the time given to `start`, by MIN_FREE_GB of
# disk, and by the stop file. Nothing here tags, pushes or releases; a
# release still needs its clock match, done by hand on a quiet machine.
#
# It trains the older format 2 (one output layer), which the releases used up to
# 0.2.6. For a network of today's shape the call of train.py below needs the
# options in docs/training.md.
#
# Settings, all overridable from the environment:
#   START     network the run starts from          (nets/archive/<Cargo version>.nnue)
#   GEN_BIN   binary that generates                (engines/v<version>-pgo)
#   PLAY_BIN  binary that plays the test matches   (engines/v<version>/MoruMori-1)
#   BASE      data files every round trains on     (the generations before the loop)
#   HIDDEN    width of the networks trained        (512; both binaries must be built for it)
#   SEGMENT   positions per segment                (20000000)
#   BUDGETS   node budgets to alternate            ("2500 1250")
#   THREADS   generator threads                    (30)
#   GEN_OPTS  more options for the generator       ("", for instance "siblings 1000";
#             the binary in GEN_BIN must know them)
#   PROMOTE   Elo over the best network to promote (7)
#   MIN_FREE_GB  stop generating below this much free disk (15)
set -euo pipefail
cd "$(dirname "$0")/.."
shopt -s nullglob

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
LOOP=${LOOP:-data/loop}
NETS=${NETS:-nets/loop}
START=${START:-nets/archive/$version.nnue}
GEN_BIN=${GEN_BIN:-engines/v$version-pgo}
PLAY_BIN=${PLAY_BIN:-engines/v$version/MoruMori-1}
BASE=${BASE:-data/gen0.bin data/gen1.bin data/gen2.bin data/gen3.bin data/gen3x.bin data/gen3n.bin}
HIDDEN=${HIDDEN:-512}
SEGMENT=${SEGMENT:-20000000}
BUDGETS=(${BUDGETS:-2500 1250})
GEN_OPTS=${GEN_OPTS:-}
THREADS=${THREADS:-30}
PROMOTE=${PROMOTE:-7}
MIN_FREE_GB=${MIN_FREE_GB:-15}
PYTHON=${PYTHON:-.venv/bin/python}

say() { echo "[$(date '+%m-%d %H:%M')] $*" | tee -a "$LOOP/log.txt"; }
alive() { [[ -f $LOOP/$1.pid ]] && kill -0 "$(cat "$LOOP/$1.pid")" 2>/dev/null; }
free_gb() { df -BG --output=avail "$LOOP" | tail -1 | tr -dc 0-9; }
over() { (( $(date +%s) >= $(cat "$LOOP/until") )); }

generate() {
  echo $$ > "$LOOP/gen.pid"
  # A segment cut short by a crash or a reboot is still whole records.
  for part in "$LOOP"/seg-*.part; do mv "$part" "${part%.part}.bin"; done
  while ! over && [[ ! -e $LOOP/STOP ]]; do
    if (( $(free_gb) < MIN_FREE_GB )); then
      say "generator: less than ${MIN_FREE_GB}G of disk left, stopping"
      break
    fi
    segs=("$LOOP"/seg-*.bin)
    i=$(( ${#segs[@]} + 1 ))
    budget=${BUDGETS[$(( (i - 1) % ${#BUDGETS[@]} ))]}
    part=$LOOP/seg-$(printf %04d "$i")-n$budget.part
    with=$(cat "$LOOP/best.txt")
    line=$(MORUMORI_NET=$NETS/best.nnue nice -n 19 "$GEN_BIN" datagen "$part" \
             threads "$THREADS" nodes "$budget" positions "$SEGMENT" $GEN_OPTS 2>&1 | tail -1)
    mv "$part" "${part%.part}.bin"
    say "segment $i ($budget nodes${GEN_OPTS:+, $GEN_OPTS}, network $with): $line"
  done
  say "generator finished"
}

# Elo of the first network over the second at fixed nodes, as "elo margin".
match() {
  ENGINE=$PLAY_BIN CONC=${CONC:-16} ROUNDS=${ROUNDS:-505} scripts/nets.sh "new=$1" "old=$2" 2>&1 |
    sed -n 's/^Elo: \([-0-9.a-z]*\) +\/- \([0-9.a-z]*\).*/\1 \2/p' | tail -1
}

train() {
  echo $$ > "$LOOP/train.pid"
  local seen=-1
  while [[ ! -e $LOOP/STOP ]]; do
    segs=("$LOOP"/seg-*.bin)
    if (( ${#segs[@]} == seen )); then
      # Nothing new. Once the generator has ended there never will be.
      alive gen || break
      sleep 30
      continue
    fi
    seen=${#segs[@]}
    nets=("$NETS"/r[0-9]*.nnue)
    name=r$(printf %03d $(( ${#nets[@]} + 1 )))
    # shellcheck disable=SC2086
    if ! "$PYTHON" train/train.py --data $BASE "${segs[@]}" data/farm/*.bin --out "$NETS/$name.nnue" \
           --hidden "$HIDDEN" --engine "$PLAY_BIN" > "$LOOP/$name.train.log" 2>&1; then
      say "round $name: training failed, see $LOOP/$name.train.log"
      rm -f "$NETS/$name.nnue" "$NETS/$name.pt"
      sleep 120
      continue
    fi
    if ! grep -q 'engine reproduces the network exactly' "$LOOP/$name.train.log"; then
      say "round $name: the engine does not reproduce the network, not used"
      mv "$NETS/$name.nnue" "$NETS/$name.rejected"
      continue
    fi
    positions=$(tr '\r' '\n' < "$LOOP/$name.train.log" | sed -n 's/^\([0-9,]*\) training positions.*/\1/p' | tr -d ,)
    loss=$(tr '\r' '\n' < "$LOOP/$name.train.log" | sed -n 's/.*held-out loss \([0-9.]*\).*/\1/p' | tail -1)
    read -r elo margin < <(match "$NETS/$name.nnue" "$NETS/best.nnue") || true
    if cmp -s "$NETS/best.nnue" "$START"; then
      # Nothing has been promoted yet: the best network is the starting one,
      # and the same match played twice would give the same games.
      curve=${elo:-} curve_margin=${margin:-}
    else
      read -r curve curve_margin < <(match "$NETS/$name.nnue" "$START") || true
    fi
    verdict=kept
    if [[ -n ${elo:-} ]] && awk -v e="$elo" -v p="$PROMOTE" 'BEGIN { exit !(e + 0 > p + 0) }'; then
      cp "$NETS/$name.nnue" "$NETS/best.tmp" && mv "$NETS/best.tmp" "$NETS/best.nnue"
      echo "$name" > "$LOOP/best.txt"
      verdict=promoted
    fi
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$(date '+%m-%d %H:%M')" "$name" "${positions:-?}" "${loss:-?}" \
      "${elo:-?}" "${margin:-?}" "${curve:-?}" "${curve_margin:-?}" "$verdict" >> "$LOOP/rounds.tsv"
    say "round $name: ${positions:-?} positions, held-out loss ${loss:-?}, ${elo:-?} +/- ${margin:-?} over the best," \
        "${curve:-?} +/- ${curve_margin:-?} over the start: $verdict"
  done
  say "trainer finished"
}

status() {
  [[ -d $LOOP ]] || { echo "the loop has never run here"; exit 0; }
  echo "generator $(alive gen && echo running || echo stopped), trainer $(alive train && echo running || echo stopped)," \
       "ends $(date -d "@$(cat "$LOOP/until")" '+%m-%d %H:%M'), $(free_gb)G of disk free, best network $(cat "$LOOP/best.txt")"
  segs=("$LOOP"/seg-*.bin)
  total=0
  for s in "${segs[@]}"; do total=$(( total + $(stat -c %s "$s") / 32 )); done
  echo "${#segs[@]} finished segments, $total positions"
  for part in "$LOOP"/seg-*.part; do echo "in progress: $part, $(( $(stat -c %s "$part") / 32 )) positions"; done
  if [[ -f $LOOP/rounds.tsv ]]; then
    echo
    { printf 'when\tround\tpositions\tloss\tvs best\t+/-\tvs start\t+/-\tverdict\n'; cat "$LOOP/rounds.tsv"; } | column -t -s $'\t'
  fi
}

case ${1:-} in
  start)
    [[ -n ${2:-} ]] || { echo "usage: scripts/loop.sh start HH:MM" >&2; exit 2; }
    for f in "$START" "$GEN_BIN" "$PLAY_BIN" "$PYTHON" $BASE; do
      [[ -e $f ]] || { echo "missing: $f" >&2; exit 2; }
    done
    mkdir -p "$LOOP" "$NETS" data/farm
    if alive gen || alive train; then echo "the loop is already running (scripts/loop.sh status)" >&2; exit 2; fi
    until=$(date -d "$2" +%s)
    (( until > $(date +%s) )) || until=$(date -d "tomorrow $2" +%s)
    echo "$until" > "$LOOP/until"
    rm -f "$LOOP/STOP"
    if [[ ! -f $NETS/best.nnue ]]; then
      cp "$START" "$NETS/best.nnue"
      echo "start ($START)" > "$LOOP/best.txt"
    fi
    say "loop started: until $(date -d "@$until" '+%m-%d %H:%M'), segments of $SEGMENT at ${BUDGETS[*]} nodes," \
        "generator $GEN_BIN, start network $START"
    setsid nohup "$0" _generate > "$LOOP/gen.out" 2>&1 < /dev/null &
    setsid nohup "$0" _train > "$LOOP/train.out" 2>&1 < /dev/null &
    ;;
  stop)
    touch "$LOOP/STOP"
    for part in "$LOOP"/seg-*.part; do touch "$part.stop"; done
    echo "stopping: the generator ends after the games in progress, the trainer after its round"
    ;;
  status) status ;;
  _generate) generate ;;
  _train) train ;;
  *) sed -n '2,8p' "$0"; exit 2 ;;
esac
