#!/usr/bin/env bash
# MoruMori-1 for every Windows from 95 and NT 4 on: repository ->
# $OUT/MoruMori-1-win95.exe (default target/retro), one file with the network in
# it that asks for nothing but KERNEL32.DLL. It needs a 486 with an arithmetic
# unit or better and, by count, 96 MB of memory.
#
# Needs MinGW-w64 for 32 bits (apt: gcc-mingw-w64-i686, Homebrew: mingw-w64) or
# another GCC or Clang for Windows, named by CC.
set -euo pipefail
cd "$(dirname "$0")/.."
export OUT=${OUT:-$PWD/target/retro}
C=$(retro/translate.sh | tail -1)
OUT=$(dirname "$C")
EXE=$OUT/MoruMori-1-win95.exe
# No C library: those of today ask for more than Windows 95 has.
${CC:-i686-w64-mingw32-gcc} -O2 -march=i486 -mtune=pentium -std=gnu99 -fno-strict-aliasing -fomit-frame-pointer -fno-math-errno -DNDEBUG \
  -fno-tree-loop-distribute-patterns -fno-stack-check -fno-stack-protector -fno-asynchronous-unwind-tables -mno-stack-arg-probe \
  -s -nostdlib -nostartfiles -o "$EXE" "$C/host.c" "$C/engine.c" -lgcc -lkernel32 \
  -Wl,-e,_start,--subsystem,console:4.0,--major-os-version,4,--minor-os-version,0,--stack,8388608,--disable-dynamicbase,--disable-nxcompat
cat "$C/MORUMORI.NNU" >> "$EXE"
echo "$EXE"
