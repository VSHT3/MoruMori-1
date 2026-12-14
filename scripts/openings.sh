#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p data
case "${OPENINGS:-v1}" in
  v1)
    book="$PWD/data/MoruMori-v1.epd"
    generate=("$1" openings)
    ;;
  v2)
    # Search-filtered positions depend on the exact build and network.
    # Cache separately from the four-ply v1 set and other experiments.
    count=${OPENING_COUNT:-8192}
    [[ $count =~ ^[1-9][0-9]*$ ]] || { echo "Invalid OPENING_COUNT" >&2; exit 2; }
    inputs=("$1")
    if [[ -n ${MORUMORI_NET:-} && $MORUMORI_NET != none ]]; then
      inputs+=("$MORUMORI_NET")
    fi
    key=$({ printf '%s\n' "${MORUMORI_NET:-embedded}"; shasum -a 256 "${inputs[@]}"; } | shasum -a 256)
    book="$PWD/data/MoruMori-v2-${key:0:16}-$count.epd"
    generate=("$1" openings2 count "$count" threads "${CONC:-$(getconf _NPROCESSORS_ONLN)}")
    ;;
  *) echo "OPENINGS must be v1 or v2" >&2; exit 2 ;;
esac
if [[ ! -s $book ]]; then
  trap 'rm -f "$book.$$"' EXIT
  "${generate[@]}" > "$book.$$"
  test -s "$book.$$"
  mv "$book.$$" "$book"
fi
printf '%s\n' "$book"
