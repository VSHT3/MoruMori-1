#!/usr/bin/env bash
# Builds MoruMori-1 for the PlayStation Portable: out/psp/MoruMori-1/EBOOT.PBP.
# Needs Rust nightly with its sources (rustup component add rust-src
# --toolchain nightly), Python 3, and `cargo install cargo-psp` for prxgen,
# which turns the program into the form the console loads.
set -euo pipefail
cd "$(dirname "$0")/.."
# A file with several networks (18 MB each) does not fit the first model, so
# somebody has to choose.
net=../nets/MoruMori-1.nnue
if [ -z "${MORUMORI_BUNDLE:-}" ] && [ "$(wc -c <$net)" -gt 20000000 ]; then
  echo "$net holds several networks, the first PSP has room for one. Set MORUMORI_BUNDLE" >&2
  echo "to a file with one network for every model, or to $net for the PSP-2000 and later." >&2
  exit 1
fi
export MORUMORI_BUNDLE=${MORUMORI_BUNDLE:-$net}
target=${CARGO_TARGET_DIR:-target}
# The processor is the console's, not this computer's (../.cargo), and the
# program is one piece (-N), because prxgen makes one of it either way.
export RUSTFLAGS="-C target-cpu=mips2 -C link-arg=-N"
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
