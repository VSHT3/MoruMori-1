#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p data
book="$PWD/data/MoruMori-v1.epd"
if [[ ! -s $book ]]; then
  trap 'rm -f "$book.$$"' EXIT
  "$1" openings > "$book.$$"
  test -s "$book.$$"
  mv "$book.$$" "$book"
fi
printf '%s\n' "$book"
