#!/bin/bash
# Builds the page into web/dist: the engine as WebAssembly, the network beside
# it, the page as it is. Then: cd web/dist && python3 -m http.server
# Needs Rust with the target: rustup target add wasm32-wasip1
set -euo pipefail
cd "$(dirname "$0")/.."
net=${MORUMORI_BUNDLE:-nets/MoruMori-1.nnue}
dist=web/dist
target=${CARGO_TARGET_DIR:-target}
rm -rf $dist
mkdir -p $dist

hash() { if command -v shasum >/dev/null; then shasum -a 256 "$1"; else sha256sum "$1"; fi | cut -c1-12; }
size() { wc -c <"$1" | tr -d ' '; }

# Twice: `relaxed` has dot products that not every browser knows.
code() { # name, more target features
  RUSTFLAGS="-C target-feature=+simd128,+bulk-memory$2 -C strip=symbols" \
    cargo build --release --features net-apart --target wasm32-wasip1 --target-dir "$target/web"
  file=$1-$(hash "$target/web/wasm32-wasip1/release/MoruMori-1.wasm").wasm
  cp "$target/web/wasm32-wasip1/release/MoruMori-1.wasm" "$dist/$file"
}
code engine ""; plain=$file
code relaxed ",+relaxed-simd"; relaxed=$file

network=network-$(hash "$net").bin
gzip -9 -n -c "$net" >"$dist/$network"
cp web/{index.html,style.css,page.js,engine.js,worker.js} $dist/
cat >$dist/files.js <<END
// Written by web/build.sh.
export const FILES = {
  version: '$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)',
  code: '$plain',
  relaxed: '$relaxed',
  network: '$network',
  packed: $(size "$dist/$network"),
  size: $(size "$net"),
}
END
ls -l $dist | awk 'NR > 1 { print $5, $9 }'
