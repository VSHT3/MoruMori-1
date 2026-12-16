#!/usr/bin/env bash
# Prints the path of the opening book for the match scripts, making it first
# if needed. OPENINGS picks it: v1 (default), v2, v3, or the path of an EPD
# file we generated (absolute, or relative to the repository root), so that
# every test can play one fixed book.
set -euo pipefail
cd "$(dirname "$0")/.."
case "${OPENINGS:-v1}" in
  v1)
    book="$PWD/data/MoruMori-v1.epd"
    generate=("$1" openings)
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
      echo "OPENINGS must be v1, v2, v3 or a readable nonempty EPD file: $book" >&2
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
