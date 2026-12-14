#!/usr/bin/env bash
# Profile-guided build: compile once with instrumentation, run the bench to
# record which paths are hot, then compile again using that profile.
#   scripts/pgo.sh            -> target/pgo/release/MoruMori-1
# Needs an llvm-profdata of the same LLVM version as rustc (`rustc -vV`).
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ -n ${PROFDATA:-} ]]; then
  profdata=$(command -v "$PROFDATA") || { echo "llvm-profdata not found: $PROFDATA" >&2; exit 1; }
else
  sysroot=$(rustc --print sysroot)
  host=$(rustc -vV | sed -n 's/^host: //p')
  profdata="$sysroot/lib/rustlib/$host/bin/llvm-profdata"
  if [[ ! -x $profdata ]]; then
    profdata=$(command -v llvm-profdata) || {
      echo "matching llvm-profdata unavailable; run rustup component add llvm-tools-preview" >&2
      exit 1
    }
  fi
fi
llvm_version=$(rustc -vV | sed -n 's/^LLVM version: //p')
if ! "$profdata" --version | grep -Fq "LLVM version $llvm_version"; then
  echo "llvm-profdata does not match rustc LLVM $llvm_version; run rustup component add llvm-tools-preview or set PROFDATA to a matching binary" >&2
  exit 1
fi
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
FLAGS="-C target-cpu=native"

RUSTFLAGS="$FLAGS -C profile-generate=$work/raw" cargo build --release --target-dir target/pgo-gen
bin=target/pgo-gen/release/MoruMori-1
# The workload: the standard bench plus a deeper pass, so both shallow and
# deep search paths are represented.
"$bin" bench 13 >/dev/null
"$bin" bench 15 >/dev/null
"$profdata" merge -o "$work/merged.profdata" "$work/raw"
RUSTFLAGS="$FLAGS -C profile-use=$work/merged.profdata" cargo build --release --target-dir target/pgo
echo "built target/pgo/release/MoruMori-1"
target/pgo/release/MoruMori-1 bench | tail -1
