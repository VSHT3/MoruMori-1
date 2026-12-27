#!/usr/bin/env bash
# Round robin between networks, every move searched to a fixed number of
# nodes, so the result does not depend on machine load (and says nothing
# about speed: compare networks of different sizes on the clock as well).
#
#   scripts/nets.sh a=nets/a.nnue b=nets/b.nnue c=@engines/wide ...
#
# name=file.nnue plays $ENGINE with that network; name=@binary plays another
# binary with the network built into it; name=file.nnue@binary plays that
# binary with that network (for a network shape $ENGINE was not built for).
#   ENGINE  binary for the name=file form     (default target/release/MoruMori-1)
#   NODES   nodes per move                    (default 30000)
#   ROUNDS  openings per pair of networks     (default 100, see below)
#   CONC    games at once                     (default 16)
#   SEED    opening shuffle                   (default 1)
#   AFFINITY  CPUs to bind the games to, as 16-31 or 3,5,7-11 (default: the
#           line in data/affinity-nets if this machine has that file, else
#           none). At fixed nodes a game does not care how fast its core is,
#           so on a processor with fast and slow cores these games can have
#           the slow ones, and a match on the clock the fast ones, at the
#           same time.
#   ADJUDICATE  0 plays every game to its end (default 1: a game is given up
#           when one side has been 600 or more behind for three moves, and
#           called a draw from move 34 when both sides have stayed within
#           20 for eight moves: the rule the Stockfish testers use. It ends
#           decided games early and changes very few results.)
#
# fastchess numbers the pairings of a round robin consecutively and gives
# pairing i the opening i mod ROUNDS. If ROUNDS shares a factor with the
# number of pairings per round, an opening keeps returning to the same pair
# of players, and at fixed nodes that replays the identical game: with ten
# pairings and 100 rounds each pair meets on only ten openings, ten times
# each, and the reported error margin is far too small. ROUNDS is therefore
# raised until it has no common factor with the number of pairings (lowered,
# where the book has too few lines); then every pair plays every opening
# exactly once, both colours.
set -euo pipefail
cd "$(dirname "$0")/.."
ENGINE=${ENGINE:-target/release/MoruMori-1}
NODES=${NODES:-30000}
ROUNDS=${ROUNDS:-100}
CONC=${CONC:-16}
SEED=${SEED:-1}
AFFINITY=${AFFINITY:-$(cat data/affinity-nets 2>/dev/null || true)}
affinity=()
[[ -n $AFFINITY ]] && affinity=(-use-affinity "$AFFINITY")
adjudicate=()
[[ ${ADJUDICATE:-1} == 0 ]] || adjudicate=(-resign movecount=3 score=600 -draw movenumber=34 movecount=8 score=20)
# An engine that cannot use a network says so in an info string and plays on
# with the one it was built with: the table would show that one under this name.
takes() {
  local said
  said=$(printf 'uci\nsetoption name EvalFile value %s\nisready\nquit\n' "$2" | "$1")
  [[ $said == *"option name EvalFile "* ]] || { echo "$1 has no option EvalFile" >&2; exit 2; }
  said=$(sed -n '/^uciok/,/^readyok/ s/^info string //p' <<< "$said")
  [[ -z $said ]] || { echo "$1 does not play $2: $said" >&2; exit 2; }
}
(( $# >= 2 )) || { echo "usage: scripts/nets.sh name=net.nnue name=net.nnue ..." >&2; exit 2; }

players=()
for spec in "$@"; do
  name=${spec%%=*}
  what=${spec#*=}
  if [[ $what == @* ]]; then
    [[ -x ${what#@} ]] || { echo "no such binary: ${what#@}" >&2; exit 2; }
    players+=(-engine "cmd=${what#@}" "name=$name")
  elif [[ $what == *@* ]]; then
    [[ -f ${what%@*} ]] || { echo "no such network: ${what%@*}" >&2; exit 2; }
    [[ -x ${what#*@} ]] || { echo "no such binary: ${what#*@}" >&2; exit 2; }
    takes "${what#*@}" "${what%@*}"
    players+=(-engine "cmd=${what#*@}" "name=$name" "option.EvalFile=${what%@*}")
  else
    [[ -f $what ]] || { echo "no such network: $what" >&2; exit 2; }
    takes "$ENGINE" "$what"
    players+=(-engine "cmd=$ENGINE" "name=$name" "option.EvalFile=$what")
  fi
done

pairings=$(( $# * ($# - 1) / 2 ))
gcd() { local a=$1 b=$2; while (( b )); do local t=$(( a % b )); a=$b; b=$t; done; echo "$a"; }
while (( $(gcd "$ROUNDS" "$pairings") != 1 )); do ROUNDS=$(( ROUNDS + 1 )); done

BOOK=$(bash scripts/openings.sh "$ENGINE")
lines=$(grep -c . "$BOOK")
if (( ROUNDS > lines )); then  # past its end the book starts again, and with it the same games
  ROUNDS=$lines
  while (( $(gcd "$ROUNDS" "$pairings") != 1 )); do ROUNDS=$(( ROUNDS - 1 )); done
fi
echo "$# networks, $pairings pairings, $ROUNDS openings per pair, $NODES nodes per move, seed $SEED"
fastchess "${players[@]}" \
  -each "nodes=$NODES" option.Hash=32 option.Threads=1 \
  -openings "file=$BOOK" format=epd order=random -srand "$SEED" \
  -games 2 -rounds "$ROUNDS" -repeat ${adjudicate[@]+"${adjudicate[@]}"} ${affinity[@]+"${affinity[@]}"} \
  -concurrency "$CONC" -recover -ratinginterval 0 |
  grep -E '^(Rank| +[0-9]+ |Results of|Elo:|Games:|Ptnml)'   # table for 3+, summary for 2
rm -f config.json
