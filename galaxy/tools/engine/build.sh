#!/bin/bash
# Builds the engine that the page's search scene runs into assets/engine/:
# the source of COMMIT with trace.patch, which writes down every node of a
# search. Without network, the page has it already.
#
#   tools/engine/build.sh          the two WebAssembly files
#   tools/engine/build.sh check    these, a native engine, and check.mjs
#
# Needs Rust with the target: rustup target add wasm32-wasip1
set -euo pipefail

# origin/next/ports-all on 2026-12-24 (version 0.3.0 and what came after it).
COMMIT=1a672a3567e1f704027992a717c1ef48a9c59758

here=$(cd "$(dirname "$0")" && pwd)
galaxy=$(cd "$here/../.." && pwd)
jobs=${JOBS:-4}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# From the root: `git archive` takes only the folder it is called in.
git -C "$galaxy/.." archive --prefix=engine/ --output="$work/engine.tar" "$COMMIT"
tar -xf "$work/engine.tar" -C "$work"
cd "$work/engine"
patch -p1 --quiet --force <"$here/trace.patch"

# Twice: `relaxed` has dot products that not every browser knows.
code() { # name, more target features
  RUSTFLAGS="-C target-feature=+simd128,+bulk-memory$2 -C strip=symbols" \
    nice -n 15 cargo build --release -j "$jobs" --features net-apart,trace --target wasm32-wasip1 --target-dir "$work/web"
  mkdir -p "$galaxy/assets/engine"
  cp "$work/web/wasm32-wasip1/release/MoruMori-1.wasm" "$galaxy/assets/engine/$1.wasm"
  chmod 644 "$galaxy/assets/engine/$1.wasm"
}
code engine ""
code relaxed ",+relaxed-simd"
wc -c "$galaxy"/assets/engine/*.wasm

if [ "${1:-}" = check ]; then
  for features in "" trace; do
    nice -n 15 cargo build --release -j "$jobs" --features "$features" --target-dir "$work/native$features"
  done
  nice -n 15 node "$here/check.mjs" "$work/native/release/MoruMori-1" "$work/nativetrace/release/MoruMori-1"
fi
