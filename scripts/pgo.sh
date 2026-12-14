#!/usr/bin/env bash
# Profile-guided build: compile once with instrumentation, run the bench to
# record which paths are hot, then compile again using that profile.
#   scripts/pgo.sh            -> target/pgo/release/MoruMori-1
# Needs an llvm-profdata of the same LLVM version as rustc (`rustc -vV`).
set -euo pipefail
cd "$(dirname "$0")/.."
PROFDATA=${PROFDATA:-llvm-profdata}
command -v "$PROFDATA" >/dev/null || { echo "llvm-profdata not found (set PROFDATA=...)" >&2; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
FLAGS="-C target-cpu=native"

RUSTFLAGS="$FLAGS -C profile-generate=$work/raw" cargo build --release --target-dir target/pgo-gen
bin=target/pgo-gen/release/MoruMori-1
# The workload: the standard bench plus a deeper pass, so both shallow and
# deep search paths are represented.
"$bin" bench 13 >/dev/null
"$bin" bench 15 >/dev/null
"$PROFDATA" merge -o "$work/merged.profdata" "$work/raw"
RUSTFLAGS="$FLAGS -C profile-use=$work/merged.profdata" cargo build --release --target-dir target/pgo
echo "built target/pgo/release/MoruMori-1"
target/pgo/release/MoruMori-1 bench | tail -1
