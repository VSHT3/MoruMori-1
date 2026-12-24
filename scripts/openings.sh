#!/usr/bin/env bash
# Prints the path of the opening book for the match scripts, making it first
# if needed. OPENINGS picks it: v1 (default here), v2, v3, v4 (default of
# scripts/sprt.sh), calm, or the path of an EPD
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
  calm)
    # One fixed file in git like v4, from the same generator and the same
    # stream of random positions, only nearer to level: one side leads by 10
    # to 50 cp after a 30,000-node search. For the question whether v4 rewards
    # the wrong changes (docs/testing.md); not a default of anything.
    # Made 2026-12-24 with `openings2 count 8192 min 10 margin 50 nodes 30000`,
    # bench 1389273.
    printf '%s\n' "$PWD/books/MoruMori-calm.epd"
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
      echo "OPENINGS must be v1, v2, v3, v4, calm or a readable nonempty EPD file: $book" >&2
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
