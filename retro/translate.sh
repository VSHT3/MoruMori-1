#!/usr/bin/env bash
# The engine as C: repository -> $OUT/c (default target/retro/c), a folder that
# any 32- or 64-bit GCC or Clang makes a program of:
#
#   cc -O2 -std=gnu99 -fno-strict-aliasing -o morumori engine.c host.c -lm
#   cat MORUMORI.NNU >> morumori      # or leave the file beside it
#
# Needs Rust with the target wasm32-wasip1 (`rustup target add wasm32-wasip1`)
# and wabt's wasm-strip and wasm2c (Apache License 2.0), which are downloaded
# into $OUT/tools unless WABT names a folder that has them in bin/.
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=$(mkdir -p "${OUT:-target/retro}" && cd "${OUT:-target/retro}" && pwd)
NET=${MORUMORI_BUNDLE:-nets/MoruMori-1.nnue}

if [ -z "${WABT:-}" ]; then
  V=1.0.39
  WABT=$OUT/tools/wabt-$V
  if [ ! -x "$WABT/bin/wasm2c" ]; then
    case $(uname -s)-$(uname -m) in
      Linux-x86_64) SYSTEM=linux-x64 ;;
      Darwin-arm64) SYSTEM=macos-arm64 ;;
      *) echo "no ready wabt for this system: build it and set WABT" >&2; exit 1 ;;
    esac
    mkdir -p "$OUT/tools"
    curl -fL "https://github.com/WebAssembly/wabt/releases/download/$V/wabt-$V-$SYSTEM.tar.gz" | tar xz -C "$OUT/tools"
  fi
fi

# MORUMORI_WASM: a module made elsewhere, where there is no Rust.
WASM=${MORUMORI_WASM:-}
if [ -z "$WASM" ]; then
  # No SIMD: wasm2c would need another library for it.
  RUSTFLAGS="-C target-cpu=generic" cargo build --release --target wasm32-wasip1 --features hosted --target-dir "$OUT/rust"
  WASM=$OUT/rust/wasm32-wasip1/release/MoruMori-1.wasm
fi

mkdir -p "$OUT/c"
"$WABT/bin/wasm-strip" "$WASM" -o "$OUT/engine.wasm"
"$WABT/bin/wasm2c" "$OUT/engine.wasm" -n morumori -o "$OUT/engine.c"
# Two changes for speed (wasm-rt.h says why): where the memory lies is known
# from the instance, and a load whose result is not used need not happen.
sed -E \
  -e 's/^#define MEM_ADDR\(mem, addr, n\) &\(\(mem\)->data\[addr\]\)$/#define MEM_ADDR(mem, addr, n) MEMORY_ADDRESS(mem, addr)/' \
  -e 's/^#define FORCE_READ_(INT|FLOAT)\(var\).*/#define FORCE_READ_\1(var)/' \
  -e '/^#include <alloca.h>$/d' \
  "$OUT/engine.c" > "$OUT/c/engine.c"
mv "$OUT/engine.h" "$OUT/c/"
grep -q MEMORY_ADDRESS "$OUT/c/engine.c" || { echo "wasm2c writes other code than this script knows" >&2; exit 1; }
{
  echo "#define NETWORK_BYTES $(wc -c < "$NET" | tr -d ' ')u"
  sed -n 's/.*wasm_rt_allocate_funcref_table(.*, \([0-9]*\), [0-9]*);.*/#define TABLE_ENTRIES \1/p' "$OUT/c/engine.c"
} > "$OUT/c/sizes.h"
cp retro/host.c retro/wasm-rt.h LICENSE "$OUT/c/"
cp "$NET" "$OUT/c/MORUMORI.NNU"
echo "$OUT/c"
