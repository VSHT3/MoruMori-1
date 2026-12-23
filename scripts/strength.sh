#!/usr/bin/env bash
# Local strength estimate: MoruMori against Stockfish limited to a stated
# rating (its UCI_LimitStrength and UCI_Elo options, 1320 to 3190).
#
#   scripts/strength.sh [engine] [level ...]      default levels: 3100 3190
#   SF=stockfish  TC=5+0.05  GAMES=200  CONC=8  NET=other.nnue
#   AFFINITY=0,2,4,6   CPUs to bind the games to (one kind of core only)
#   ADJUDICATE=0       play every game out (default: Fishtest's resign and
#                      draw rule, as in scripts/nets.sh)
#
# Measurement only (project rules, CONTRIBUTING.md): nothing from these games may reach
# training, tuning or test positions. The games go to data/strength/, which
# no other script reads. Run it on an otherwise idle machine.
#
# What the number is worth: the rating printed is the level plus the Elo
# difference of the match. It is a local estimate, not a list rating. The
# limited mode is calibrated at a much slower clock and weakens Stockfish
# by making it play a worse move now and then, which no ordinary opponent
# does. Two levels that disagree by more than their margins show how far to
# trust it; a score above about 75% means the level is too low to say much,
# and 3190 is the highest there is.
set -euo pipefail
cd "$(dirname "$0")/.."
ENGINE=${1:-target/release/MoruMori-1}
(( $# )) && shift
LEVELS=("$@")
(( ${#LEVELS[@]} )) || LEVELS=(3100 3190)
SF=${SF:-stockfish}
TC=${TC:-5+0.05}
GAMES=${GAMES:-200}
CONC=${CONC:-8}
command -v fastchess >/dev/null || { echo "fastchess not found on PATH" >&2; exit 1; }
command -v "$SF" >/dev/null || { echo "Stockfish not found (set SF=/path/to/stockfish)" >&2; exit 1; }
[[ -x $ENGINE ]] || { echo "no such engine: $ENGINE" >&2; exit 1; }

BOOK=$(bash scripts/openings.sh "$ENGINE")
mkdir -p data/strength
stamp=$(date -u +%Y%m%dT%H%M%SZ)
ours=(-engine "cmd=$ENGINE" name=MoruMori)
[[ -n ${NET:-} ]] && ours+=("option.EvalFile=$NET")
extra=()
if [[ ${ADJUDICATE:-1} != 0 ]]; then
  extra+=(-resign movecount=3 score=600 -draw movenumber=34 movecount=8 score=20)
fi
if [[ -n ${AFFINITY:-} ]]; then extra+=(-use-affinity "$AFFINITY"); fi
uci() { printf 'uci\nquit\n' | "$1" | sed -n 's/^id name //p'; }
echo "$(uci "$ENGINE")${NET:+ with $NET} against $(uci "$SF"), $TC, $GAMES games per level, $CONC at a time"

for level in "${LEVELS[@]}"; do
  out=$(fastchess "${ours[@]}" \
    -engine "cmd=$SF" "name=Stockfish-$level" option.UCI_LimitStrength=true "option.UCI_Elo=$level" \
    -each "tc=$TC" option.Hash=64 option.Threads=1 \
    -openings "file=$BOOK" format=epd order=random \
    -games 2 -rounds $((GAMES / 2)) -repeat ${extra[@]+"${extra[@]}"} \
    -pgnout "file=data/strength/$stamp-$level.pgn" \
    -concurrency "$CONC" -recover -ratinginterval 0)
  games=$(grep -E '^Games:' <<<"$out" | tail -1)
  read -r elo margin < <(grep -E '^Elo:' <<<"$out" | tail -1 | sed -E 's/^Elo: ([-0-9.a-z]+) \+\/- ([0-9.a-z]+).*/\1 \2/')
  echo "limited to $level: $games"
  awk -v l="$level" -v e="$elo" -v m="$margin" 'BEGIN { printf "  -> about %.0f +/- %.0f\n", l + e, m }'
done
rm -f config.json
