#!/usr/bin/env bash
# Local strength estimate on the scale of the public CCRL lists: MoruMori
# against ordinary engines that have a rating there, each at full strength.
#
#   scripts/gauntlet.sh [engine]
#   TC=10+0.1  GAMES=60 (per opponent)  CONC=8  NET=other.nnue
#   AFFINITY=0,2,4,6   CPUs to bind the games to: one kind of core only
#   SET=top            the second set, rated near the top of the lists
#                      (default: the modern four)
#   OPPONENTS=file     lines of: name  binary  blitz-rating  40/15-rating
#   REFERENCE=1        add Stockfish 11 to the default set, as the line
#                      that links today's numbers to the earlier ones
#   VARIANT=fischerandom   Chess960, from the book `frc`. The ratings below are
#                      of standard chess, so OPPONENTS has to name the set,
#                      with one rating each: that on the Chess960 list
#
# Measurement only (project rules, CONTRIBUTING.md): nothing from these games may reach
# training, tuning or test positions. The games go to data/strength/, which
# no other script reads. Run it on an otherwise idle machine, or on cores
# nothing else may use.
#
# The opponents are built from their authors' sources at the tagged version
# and kept outside this repository; only their binaries are named here, in
# engines/opponents/. An opponent whose binary is missing is left out with
# a note. The default set, with the ratings of the two lists as downloaded
# on 2026-12-16 (computerchess.org.uk, "all versions", one CPU):
#
#   RubiChess 20240817   Blitz 3693   40/15 3567
#   Stockfish 12               3657         3542   (sf_12, nn-82215d0fd0df)
#   Seer 2.8.0                 3641         3542   (net q0x35ddef41)
#   Koivisto 9.0               3632         3522
#   Stockfish 11               3564         3491   (REFERENCE=1 only)
#
# SET=top measures the distance to the top of the lists, and takes over once
# a version scores more than about 75% against the four: open-source
# engines rated 3745-3775 Blitz, each built at its rated tag
# with its official network and its bench checked against the authors'
# (Blitz list of 2026-12-12, 40/15 list of 2026-12-14, read 2026-12-18,
# "all versions", one CPU). They take Hash and Threads as the others do and
# carry their networks inside the binary. They play with their own default
# move overhead, as on the lists: 100 ms for PlentyChess and Reckless, 10
# ms for Obsidian and Stormphrax, none to set for Viridithas; the 100 ms
# cost the first two some time at 10+0.1.
# Static x86-64-v3 copies for rented machines are kept beside the match
# kit's other binaries on the main machine, with the same benches.
#
#   PlentyChess 8.0.0    Blitz 3773   40/15 3617
#   Reckless 0.9.0             3769         3621
#   Viridithas 20.0.0          3751         3610   (net sandhi)
#   Obsidian 16.0              3749         3605
#   Stormphrax 8.0.0           3747         3607
#
# Ethereal 14.25 would have fit, but its NNUE network is commercial and not
# in the public source; built without it, Ethereal is a much weaker engine
# than the one the lists rate.
#
# Choose opponents we score between about 25% and 75% against: a lopsided
# score moves the estimate a long way for each game won or lost. (0.2.3
# took 87% from Ethereal 12.00 at 10+0.1, and 0.2.5 69% and 62% from
# Stockfish 10 and 11, so those are now too weak to measure with.) The
# clock matters as well: rating gaps are wider at fast clocks, and CCRL
# Blitz is 2'+1" on hardware about half as fast as Nimue, so TC=60+0.6 is
# the comparable clock here and 10+0.1 overstates a lead. At 60+0.6 the
# default 60 games per opponent make about 240 games.
#
# What the number is worth. It is one rating that explains all the scores
# at once, on each list's scale, with the margin the number of games gives.
# It is not a list rating: the lists play a slower clock on other hardware
# against dozens of opponents, each opponent's own rating is uncertain by
# 10 to 18, and an engine can suit or not suit particular opponents. Expect
# it within about 30 to 50 of what the list would say.
set -euo pipefail
cd "$(dirname "$0")/.."
ENGINE=${1:-target/release/MoruMori-1}
TC=${TC:-10+0.1}
GAMES=${GAMES:-60}
CONC=${CONC:-8}
VARIANT=${VARIANT:-standard}
lists="Blitz 40/15"
if [[ $VARIANT != standard ]]; then
  [[ -n ${OPPONENTS:-} ]] || { echo "VARIANT=$VARIANT needs OPPONENTS, with ratings of Chess960" >&2; exit 1; }
  export OPENINGS=${OPENINGS:-frc}
  lists="Chess960"
fi
command -v fastchess >/dev/null || { echo "fastchess not found on PATH" >&2; exit 1; }
[[ -x $ENGINE ]] || { echo "no such engine: $ENGINE" >&2; exit 1; }

if [[ -n ${OPPONENTS:-} ]]; then
  mapfile -t opponents < <(grep -v '^ *#' "$OPPONENTS" | grep .)
elif [[ ${SET:-} == top ]]; then
  opponents=(
    "PlentyChess-8.0.0 engines/opponents/plentychess-8.0.0 3773 3617"
    "Reckless-0.9.0 engines/opponents/reckless-0.9.0 3769 3621"
    "Viridithas-20.0.0 engines/opponents/viridithas-20.0.0 3751 3610"
    "Obsidian-16.0 engines/opponents/obsidian-16.0 3749 3605"
    "Stormphrax-8.0.0 engines/opponents/stormphrax-8.0.0 3747 3607"
  )
elif [[ -n ${SET:-} ]]; then
  echo "unknown SET=$SET (top, or leave it unset for the modern four)" >&2; exit 1
else
  opponents=(
    "RubiChess-20240817 engines/opponents/rubichess-20240817 3693 3567"
    "Stockfish-12 engines/opponents/stockfish-12 3657 3542"
    "Seer-2.8.0 engines/opponents/seer-2.8.0 3641 3542"
    "Koivisto-9.0 engines/opponents/koivisto-9.0 3632 3522"
  )
  [[ -n ${REFERENCE:-} ]] && opponents+=("Stockfish-11 engines/opponents/stockfish-11 3564 3491")
fi
present=()
for line in "${opponents[@]}"; do
  read -r name binary _ <<<"$line"
  if [[ ! -x $binary ]]; then
    echo "opponent $name left out: no binary at $binary" >&2
  elif [[ $VARIANT != standard && $(printf 'uci\nquit\n' | "$binary") != *"option name UCI_Chess960 "* ]]; then
    echo "opponent $name left out: it does not play Chess960" >&2
  else
    present+=("$line")
  fi
done
(( ${#present[@]} )) || { echo "no opponent binary found" >&2; exit 1; }
opponents=("${present[@]}")

BOOK=$(bash scripts/openings.sh "$ENGINE")
mkdir -p data/strength
stamp=$(date -u +%Y%m%dT%H%M%SZ)
ours=(-engine "cmd=$ENGINE" name=MoruMori)
[[ -n ${NET:-} ]] && ours+=("option.EvalFile=$NET")
affinity=()
[[ -n ${AFFINITY:-} ]] && affinity=(-use-affinity "$AFFINITY")
uci() { printf 'uci\nquit\n' | "$1" | sed -n 's/^id name //p' | head -1; }
echo "$(uci "$ENGINE")${NET:+ with $NET}, $TC, $GAMES games per opponent, $CONC at a time${AFFINITY:+ on CPUs $AFFINITY}, $VARIANT, own openings, one thread, 64 MB hash"

results=()
for line in "${opponents[@]}"; do
  read -r name binary blitz long <<<"$line"
  out=$(fastchess "${ours[@]}" -engine "cmd=$binary" "name=$name" \
    -each "tc=$TC" option.Hash=64 option.Threads=1 \
    -variant "$VARIANT" -openings "file=$BOOK" format=epd order=random \
    -games 2 -rounds $((GAMES / 2)) -repeat \
    -pgnout "file=data/strength/$stamp-$name.pgn" \
    ${affinity[@]+"${affinity[@]}"} -concurrency "$CONC" -recover -ratinginterval 0)
  read -r wins losses draws < <(grep -E '^Games:' <<<"$out" | tail -1 |
    sed -E 's/.*Wins: ([0-9]+), Losses: ([0-9]+), Draws: ([0-9]+).*/\1 \2 \3/')
  results+=("$name $blitz ${long:-$blitz} ${wins:-0} ${losses:-0} ${draws:-0} $(uci "$binary" | tr ' ' '_')")
  echo "  against $name ($(uci "$binary")): ${wins:-?} wins, ${losses:-?} losses, ${draws:-?} draws"
done
rm -f config.json

python3 - "$lists" "${results[@]}" <<'PY'
import math, sys

lists = [(label, column) for column, label in enumerate(sys.argv[1].split(), 1)]
rows = []
for r in sys.argv[2:]:
    name, blitz, long, w, l, d, _ = r.split()
    rows.append((name, int(blitz), int(long), int(w), int(l), int(d)))


def expected(diff):
    return 1 / (1 + 10 ** (-diff / 400))


def estimate(column):
    """The one rating under which the expected points equal the points made."""
    played = [(r[column], r[3], r[4], r[5]) for r in rows if r[3] + r[4] + r[5]]
    points = sum(w + d / 2 for _, w, l, d in played)
    games = sum(w + l + d for _, w, l, d in played)
    if not games or points in (0, games):
        return None
    low, high = 0.0, 6000.0
    for _ in range(60):
        mid = (low + high) / 2
        if sum((w + l + d) * expected(mid - a) for a, w, l, d in played) < points:
            low = mid
        else:
            high = mid
    rating = (low + high) / 2
    # Margin: the spread of the points actually made, turned into rating by
    # how fast the expected points move with it.
    variance = slope = 0.0
    for a, w, l, d in played:
        n = w + l + d
        s = (w + d / 2) / n
        variance += w * (1 - s) ** 2 + d * (0.5 - s) ** 2 + l * s ** 2
        e = expected(rating - a)
        slope += n * math.log(10) / 400 * e * (1 - e)
    return rating, 1.96 * math.sqrt(variance) / slope


print()
print(f"  {'opponent':18s} {'score':>7s}" + "".join(f"  {f'on the {label} list':>19s}" for label, _ in lists))
for row in rows:
    name, (w, l, d) = row[0], row[3:]
    n = w + l + d
    if not n:
        continue
    s = (w + d / 2) / n
    if 0 < s < 1:
        diff = -400 * math.log10(1 / s - 1)
        print(f"  {name:18s} {100 * s:6.1f}%  "
              + "        ".join(f"{row[column]:5d} -> {row[column] + diff:5.0f}" for _, column in lists))
    else:
        print(f"  {name:18s} {100 * s:6.1f}%  (all one way: no estimate from this opponent)")
total = sum(w + l + d for _, _, _, w, l, d in rows)
for label, column in lists:
    e = estimate(column)
    if e:
        print(f"about {e[0]:.0f} +/- {e[1]:.0f} on the scale of the CCRL {label} list ({total} games, local estimate)")
PY
