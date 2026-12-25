#!/usr/bin/env bash
# MoruMori-1 for MS-DOS: repository -> $OUT/MORUMORI.EXE (default target/retro),
# one file with the network and the DOS extender in it. It needs a 486 with an
# arithmetic unit or better and 64 MB of memory (less if there is room for a
# swap file on the disk).
#
# Needs what translate.sh needs, and
#   DJGPP    GCC for DOS (GPL), https://github.com/andrewwutw/build-djgpp:
#            i586-pc-msdosdjgpp-gcc in PATH or DJGPP naming its folder
#   CWSDPMI  the extender by C. W. Sandmann, free to pass on with programs under
#            its own terms (cwsdpmi.doc): CWSDPMI names the folder where its ZIP
#            was unpacked
# Nothing is downloaded.
set -euo pipefail
cd "$(dirname "$0")/.."
export OUT=${OUT:-$PWD/target/retro}
T=i586-pc-msdosdjgpp

[ -z "${DJGPP:-}" ] || PATH=$DJGPP/bin:$PATH
command -v $T-gcc > /dev/null || {
  echo "$T-gcc is missing. It is DJGPP, GCC for DOS: https://github.com/andrewwutw/build-djgpp/releases" >&2
  echo "Unpack it (we use v3.4) and name its folder: export DJGPP=/path/to/djgpp" >&2
  exit 1
}
STUB=${CWSDPMI:-.}/bin/CWSDSTUB.EXE
[ -n "${CWSDPMI:-}" ] && [ -f "$STUB" ] || {
  echo "bin/CWSDSTUB.EXE is missing. It is the DOS extender CWSDPMI: https://www.delorie.com/pub/djgpp/current/v2misc/csdpmi7b.zip" >&2
  echo "Unpack it into a folder of its own and name that: export CWSDPMI=/path/to/csdpmi7b" >&2
  exit 1
}
STUB=$(cd "$(dirname "$STUB")" && pwd)/CWSDSTUB.EXE

C=$(retro/translate.sh | tail -1)
OUT=$(dirname "$C")
$T-gcc -O2 -march=i486 -mtune=pentium -std=gnu99 -fno-strict-aliasing -fomit-frame-pointer -fno-math-errno -DNDEBUG -s \
  -o "$OUT/plain.exe" "$C/host.c" "$C/engine.c" -lm
# The extender's own start in the place of DJGPP's, then the network.
start=$(od -An -tu2 -j2 -N4 "$OUT/plain.exe" | awk 'NR == 1 {print $2 * 512 - ($1 ? 512 - $1 : 0)}')
{ cat "$STUB"; tail -c +$((start + 1)) "$OUT/plain.exe"; cat "$C/MORUMORI.NNU"; } > "$OUT/MORUMORI.EXE"
rm "$OUT/plain.exe"
echo "$OUT/MORUMORI.EXE"
