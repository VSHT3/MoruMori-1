#!/usr/bin/env bash
# Brings the rows of a self-play run (.github/workflows/selfplay.yml) home.
#
#   [GH_REPO=OWNER/NAME] scripts/selfplay_fetch.sh RUN_ID DIR
#
# Every finished piece is downloaded once, its files compared with their
# checksums, and only then moved to DIR, the moves before the rows. Their
# checksums are added to DIR/SHA256SUMS. May be
# called again while the run goes on: what is in DIR already is skipped.
set -euo pipefail
[ $# -eq 2 ] && [[ $1 =~ ^[0-9]+$ ]] || { sed -n '2,10p' "$0"; exit 2; }
run=$1
mkdir -p "$2/.fetched"
dir=$(readlink -f "$2")
gh api --paginate "repos/{owner}/{repo}/actions/runs/$run/artifacts" -q '.artifacts[] | select(.expired | not) | .name' |
  while read -r piece; do
    [[ $piece =~ ^rows-[0-9]+$ ]] || continue
    mark=$dir/.fetched/$run-$piece
    [ -e "$mark" ] && continue
    part=$(mktemp -d "$dir/.part.XXXX")
    if gh run download "$run" -n "$piece" -D "$part" < /dev/null && (cd "$part" && sha256sum -c --quiet SHA256SUMS); then
      for f in "$part"/*.bin; do
        [ ! -e "$dir/$(basename "$f")" ] || { echo "$(basename "$f") is there already"; exit 1; }
        mv "$f".* "$f" "$dir/"
      done
      cat "$part/SHA256SUMS" >> "$dir/SHA256SUMS"
      mv "$part/piece.json" "$mark"
      cat "$mark"
    else
      echo "$piece: not whole, tried again at the next call" >&2
    fi
    rm -rf "$part"
  done
cat "$dir"/.fetched/"$run"-* 2> /dev/null | awk -F'[:,]' '{ rows += $4 } END { printf "%d pieces, %d rows here\n", NR, rows }'
