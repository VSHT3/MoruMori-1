#!/usr/bin/env bash
# Builds MoruMori-1 for the PlayStation Portable: out/psp/MoruMori-1/EBOOT.PBP.
# Needs Rust nightly with its sources (rustup component add rust-src
# --toolchain nightly), Python 3, and `cargo install cargo-psp` for prxgen,
# which turns the program into the form the console loads.
set -euo pipefail
cd "$(dirname "$0")/.."
export MORUMORI_BUNDLE=${MORUMORI_BUNDLE:-../nets/MoruMori-1.nnue}
target=${CARGO_TARGET_DIR:-target}
export RUSTFLAGS="-C target-cpu=mips2" # not this computer, as ../.cargo says
mkdir -p "$target"
rustc +nightly -Z unstable-options --print target-spec-json --target mipsel-sony-psp | python3 psp/target.py > "$target/psp.json"
cargo +nightly ${CARGO_DO:-build} --release --target "$target/psp.json" -Z json-target-spec \
  -Z build-std=std,panic_abort -Z build-std-features=compiler-builtins-mem
[ -z "${CARGO_DO:-}" ] || exit 0
out=out/psp/MoruMori-1
mkdir -p $out
prxgen "$target/psp/release/MoruMori-1" "$target/MoruMori-1.prx"
python3 psp/pack.py "$target/MoruMori-1.prx" "$MORUMORI_BUNDLE" $out/EBOOT.PBP
ls -l $out
