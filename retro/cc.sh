#!/usr/bin/env bash
# MoruMori-1 for any system with POSIX and a GCC or Clang, whatever its byte
# order: repository -> $OUT/morumori (default target/retro), one file with the
# network in it.
#
#   CC="powerpc-linux-gnu-gcc -static" retro/cc.sh
#
# Without a cross compiler: take the folder $OUT/c to that system and run the
# two lines at the head of translate.sh there.
set -euo pipefail
cd "$(dirname "$0")/.."
export OUT=${OUT:-$PWD/target/retro}
C=$(retro/translate.sh | tail -1)
OUT=$(dirname "$C")
${CC:-cc} ${CFLAGS:--O2} -std=gnu99 -fno-strict-aliasing -fno-math-errno -DNDEBUG -o "$OUT/morumori" "$C/host.c" "$C/engine.c" -lm
cat "$C/MORUMORI.NNU" >> "$OUT/morumori"
echo "$OUT/morumori"
