#!/usr/bin/env bash
# The engine as C: repository -> $OUT/c (default target/retro/c), a folder that
# any 32- or 64-bit GCC or Clang makes a program of:
#
#   cc -O2 -std=gnu99 -fno-strict-aliasing -o morumori engine.c host.c -lm
#   cat MORUMORI.NNU >> morumori      # or leave the file beside it
#
# Needs Rust with the target wasm32-wasip1 (`rustup target add wasm32-wasip1`)
# and wabt's wasm-strip and wasm2c (Apache License 2.0; we use version 1.0.39)
# in PATH or in bin/ of the folder that WABT names. Nothing is downloaded.
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=$(mkdir -p "${OUT:-target/retro}" && cd "${OUT:-target/retro}" && pwd)
NET=${MORUMORI_BUNDLE:-nets/MoruMori-1.nnue}

[ -z "${WABT:-}" ] || PATH=$WABT/bin:$PATH
for tool in wasm-strip wasm2c; do
  command -v $tool > /dev/null && continue
  echo "$tool is missing. It is one of the WebAssembly tools \"wabt\": https://github.com/WebAssembly/wabt/releases" >&2
  echo "Unpack version 1.0.39 for your system and name its folder: export WABT=/path/to/wabt-1.0.39" >&2
  exit 1
done

# MORUMORI_WASM: a module made elsewhere, where there is no Rust.
WASM=${MORUMORI_WASM:-}
if [ -z "$WASM" ]; then
  # No SIMD: wasm2c would need another library for it.
  RUSTFLAGS="-C target-cpu=generic" cargo build --release --target wasm32-wasip1 --features hosted --target-dir "$OUT/rust"
  WASM=$OUT/rust/wasm32-wasip1/release/MoruMori-1.wasm
fi

# What the networks take in the engine's memory. In the lean form of the file
# (bit 13 of header word 13, docs/netformat.md) rows are missing, not there.
memory() {
  set -- $(od -An -v -tu4 -N 68 "$NET")
  if [ $((${15} >> 13 & 1)) = 0 ]; then
    wc -c < "$NET" | tr -d ' '
  else
    echo $(((${17} >> 8 & 255) * (128 + ($4 * 768 + 2) * $3 + ($5 & 65535) * (16 * $3 + 1284) + (59808 + 1488) * ${16})))
  fi
}

mkdir -p "$OUT/c"
wasm-strip "$WASM" -o "$OUT/engine.wasm"
wasm2c "$OUT/engine.wasm" -n morumori -o "$OUT/engine.c"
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
  echo "#define NETWORK_MEMORY $(memory)u"
  sed -n 's/.*wasm_rt_allocate_funcref_table(.*, \([0-9]*\), [0-9]*);.*/#define TABLE_ENTRIES \1/p' "$OUT/c/engine.c"
} > "$OUT/c/sizes.h"
cp retro/host.c retro/wasm-rt.h LICENSE "$OUT/c/"
cp "$NET" "$OUT/c/MORUMORI.NNU"
echo "$OUT/c"
