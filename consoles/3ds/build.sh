#!/usr/bin/env bash
# Builds MoruMori-1 for the Nintendo 3DS: out/3ds/MoruMori-1.3dsx.
# Needs Rust nightly with its sources (rustup component add rust-src
# --toolchain nightly) and devkitPro's 3DS tools (package 3ds-dev, or the
# container image devkitpro/devkitarm), found by DEVKITPRO.
set -euo pipefail
cd "$(dirname "$0")/.."
export DEVKITPRO=${DEVKITPRO:-/opt/devkitpro}
export DEVKITARM=$DEVKITPRO/devkitARM
export PATH=$DEVKITARM/bin:$DEVKITPRO/tools/bin:$PATH
# Each network takes 18 MB, and the first model leaves a program some 60 MB: enough
# for two, not for the three of the bundled file. So somebody has to choose.
net=../nets/MoruMori-1.nnue
if [ -z "${MORUMORI_BUNDLE:-}" ] && [ "$(wc -c <$net)" -gt 40000000 ]; then
  echo "$net holds three networks, and the first 3DS has hardly room for them. Set" >&2
  echo "MORUMORI_BUNDLE to a file with two (git show v0.3.2:nets/MoruMori-1.nnue)." >&2
  exit 1
fi
export MORUMORI_BUNDLE=${MORUMORI_BUNDLE:-$net}
# The processor is the console's, not this computer's (../.cargo).
export RUSTFLAGS="-L$DEVKITPRO/libctru/lib -lctru"
target=${CARGO_TARGET_DIR:-target}
cargo +nightly build --release --target armv6k-nintendo-3ds -Z build-std=std,panic_abort
mkdir -p out/3ds "$target/romfs"
cp "$MORUMORI_BUNDLE" "$target/romfs/MoruMori-1.nnue"
smdhtool --create "MoruMori-1" "A chess engine to play against" "Damian and Alexander" \
  "$DEVKITPRO/libctru/default_icon.png" "$target/MoruMori-1.smdh"
3dsxtool "$target/armv6k-nintendo-3ds/release/MoruMori-1.elf" out/3ds/MoruMori-1.3dsx \
  --smdh="$target/MoruMori-1.smdh" --romfs="$target/romfs"
ls -l out/3ds
