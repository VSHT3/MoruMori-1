#!/usr/bin/env bash
# Prints the path of the opening book for the match scripts, making it first
# if needed. OPENINGS picks it: v1 (default here), v2, v3, v4 (default of
# scripts/sprt.sh), v5, v6 (level), frc (Chess960), or the path of an EPD
# file we generated (absolute, or relative to the repository root), so that
# every test can play one fixed book.
set -euo pipefail
cd "$(dirname "$0")/.."
case "${OPENINGS:-v1}" in
  v1)
    book="$PWD/data/MoruMori-v1.epd"
    generate=("$1" openings)
    ;;
  v4)
    # One fixed file in git, the same for every build and machine. One side
    # leads by 40 to 75 cp after a 30,000-node search, where a game is about
    # as likely to be won as drawn: that tells two builds apart in the
    # fewest games (EXPERIMENTS.md, "Opening book v4"). Made 2026-12-17 with
    # `openings2 count 8192 min 40 margin 75 nodes 30000`, bench 1066889.
    printf '%s\n' "$PWD/books/MoruMori-v4.epd"
    exit 0
    ;;
  v5)
    # v4 without its 1,840 openings that lie 95 cp or more from level after a
    # 200,000-node search of ours (bench 1389273); the other 6,352 lines as
    # they stand in v4, in its order. The better side simply wins most of the
    # far ones, so they tell two builds apart worse than the rest: seen in 131
    # matches and again in new games, a game here says about 12% more
    # (EXPERIMENTS.md, "Do v4's openings far from level tell less again?").
    # Made 2026-12-24. Not a default: Elo on v4 and on v5 are not one measure.
    printf '%s\n' "$PWD/books/MoruMori-v5.epd"
    exit 0
    ;;
  v6)
    # Level and calm, as the rating lists' openings are, for the rating of a
    # build beside other engines and for nothing else: two of our own builds
    # draw too much here. Four random plies, eight of our own at 40,000 nodes,
    # kept if neither side leads by more than 12 cp after a 250,000-node
    # search. Made 2026-12-27 with scripts/even_book.py and the published
    # 0.3.3, bench 1276886. 4,096 lines.
    printf '%s\n' "$PWD/books/MoruMori-v6.epd"
    exit 0
    ;;
  frc)
    # For Chess960 (fastchess -variant fischerandom): one of the 960
    # starts drawn at random, one random move of each side, and kept if
    # neither side leads by more than 60 cp after a 10,000-node search. All
    # 8,192 differ. Made 2026-12-25 from seed 1 with `fischer_start` of
    # src/datagen.rs (branch data/frc), bench 1389273.
    printf '%s\n' "$PWD/books/MoruMori-frc-v1.epd"
    exit 0
    ;;
  v2 | v3)
    # Search-filtered positions depend on the exact build and network.
    # Cache separately from the four-ply v1 set and other experiments.
    # v3 keeps only positions one side leads by 90 to 130 cp after a
    # 10,000-node search: colours are paired, so the lead cancels out, and
    # fewer games end drawn whatever the two builds do.
    count=${OPENING_COUNT:-8192}
    [[ $count =~ ^[1-9][0-9]*$ ]] || { echo "Invalid OPENING_COUNT" >&2; exit 2; }
    inputs=("$1")
    if [[ -n ${MORUMORI_NET:-} && $MORUMORI_NET != none ]]; then
      inputs+=("$MORUMORI_NET")
    fi
    key=$({ printf '%s\n' "${MORUMORI_NET:-embedded}"; shasum -a 256 "${inputs[@]}"; } | shasum -a 256)
    book="$PWD/data/MoruMori-$OPENINGS-${key:0:16}-$count.epd"
    generate=("$1" openings2 count "$count" threads "${CONC:-$(getconf _NPROCESSORS_ONLN)}")
    if [[ $OPENINGS == v3 ]]; then
      generate+=(min 90 margin 130 nodes 10000)
    fi
    ;;
  *)
    book=$OPENINGS
    [[ -f $book && -r $book && -s $book ]] || {
      echo "OPENINGS must be v1, v2, v3, v4, v5, v6, frc or a readable nonempty EPD file: $book" >&2
      exit 2
    }
    [[ $book == /* ]] || book="$PWD/$book"
    printf '%s\n' "$book"
    exit 0
    ;;
esac
mkdir -p data
if [[ ! -s $book ]]; then
  trap 'rm -f "$book.$$"' EXIT
  "${generate[@]}" > "$book.$$"
  test -s "$book.$$"
  mv "$book.$$" "$book"
fi
printf '%s\n' "$book"
