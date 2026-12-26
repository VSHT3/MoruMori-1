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

# Version 0.3.2 on 2026-12-26: `bench` 1176235 nodes, the network of 0.3.1. The
# engine reads files of its own network's shape, and with several networks
# borders belong to the shape: when a version brings such a file, this has to
# be that version. The search of 2026-12-26 reads one network or several.
COMMIT=2e9c0574d2aae5a6df75a3406ebc581b5c44871e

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
  RUSTFLAGS="-C target-feature=+simd128,+bulk-memory$2 -C strip=symbols --remap-path-prefix=$HOME=~" \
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
  nice -n 15 node "$here/check.mjs" "$work/native/release/MoruMori-1" "$work/nativetrace/release/MoruMori-1" \
    "$work/engine/nets/MoruMori-1.nnue"
fi
