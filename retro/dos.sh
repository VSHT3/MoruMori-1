#!/usr/bin/env bash
# MoruMori-1 for MS-DOS: repository -> $OUT/MORUMORI.EXE (default target/retro),
# one file with the network and the DOS extender in it. It needs a 486 with an
# arithmetic unit or better and 64 MB of memory (less if there is room for a
# swap file on the disk).
#
# Needs DJGPP's cross compiler (https://github.com/andrewwutw/build-djgpp),
# i586-pc-msdosdjgpp-gcc in PATH or DJGPP naming its folder; without either it
# is downloaded into $OUT/tools. The extender is CWSDPMI, by C. W. Sandmann,
# free to pass on with programs under its own terms (cwsdpmi.doc).
set -euo pipefail
cd "$(dirname "$0")/.."
export OUT=${OUT:-$PWD/target/retro}
C=$(retro/translate.sh | tail -1)
OUT=$(dirname "$C"); T=i586-pc-msdosdjgpp

[ -z "${DJGPP:-}" ] || PATH=$DJGPP/bin:$PATH
if ! command -v $T-gcc > /dev/null; then
  if [ ! -d "$OUT/tools/djgpp" ]; then
    case $(uname -s) in Linux) S=linux64 ;; Darwin) S=osx ;; *) echo "no ready DJGPP for this system" >&2; exit 1 ;; esac
    mkdir -p "$OUT/tools"
    curl -fL "https://github.com/andrewwutw/build-djgpp/releases/download/v3.4/djgpp-$S-gcc1220.tar.bz2" | tar xj -C "$OUT/tools"
  fi
  PATH=$OUT/tools/djgpp/bin:$PATH
fi
if [ ! -f "$OUT/tools/CWSDSTUB.EXE" ]; then
  mkdir -p "$OUT/tools"
  curl -fL -o "$OUT/tools/csdpmi7b.zip" https://www.delorie.com/pub/djgpp/current/v2misc/csdpmi7b.zip
  unzip -joq "$OUT/tools/csdpmi7b.zip" bin/CWSDSTUB.EXE bin/cwsdpmi.doc -d "$OUT/tools"
fi

$T-gcc -O2 -march=i486 -mtune=pentium -std=gnu99 -fno-strict-aliasing -fomit-frame-pointer -fno-math-errno -DNDEBUG -s \
  -o "$OUT/plain.exe" "$C/host.c" "$C/engine.c" -lm
# The extender's own start in the place of DJGPP's, then the network.
start=$(od -An -tu2 -j2 -N4 "$OUT/plain.exe" | awk 'NR == 1 {print $2 * 512 - ($1 ? 512 - $1 : 0)}')
{ cat "$OUT/tools/CWSDSTUB.EXE"; tail -c +$((start + 1)) "$OUT/plain.exe"; cat "$C/MORUMORI.NNU"; } > "$OUT/MORUMORI.EXE"
rm "$OUT/plain.exe"
echo "$OUT/MORUMORI.EXE"
