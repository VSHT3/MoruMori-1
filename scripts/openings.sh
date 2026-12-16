#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p data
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
  *) echo "OPENINGS must be v1, v2 or v3" >&2; exit 2 ;;
esac
if [[ ! -s $book ]]; then
  trap 'rm -f "$book.$$"' EXIT
  "${generate[@]}" > "$book.$$"
  test -s "$book.$$"
  mv "$book.$$" "$book"
fi
printf '%s\n' "$book"
