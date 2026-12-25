#!/bin/sh
# One macOS file for every Mac: for Apple's processors, for Intel's with AVX2
# (from 2013), and for older ones. The system picks the right part itself.
#   scripts/universal.sh   -> target/universal/MoruMori-1
set -eu
cd "$(dirname "$0")/.."
missing=
for target in aarch64-apple-darwin x86_64-apple-darwin; do
    [ -d "$(rustc --print sysroot)/lib/rustlib/$target" ] || missing="$missing $target"
done
if [ -n "$missing" ]; then
    echo "Rust (https://rustup.rs) has no library for the other kind of Mac yet: rustup target add$missing" >&2
    exit 1
fi
out=target/universal
mkdir -p $out
build() {
    RUSTFLAGS="-C target-cpu=$2" cargo build --release --locked --target "$1" --target-dir "target/universal-$2"
    cp "target/universal-$2/$1/release/MoruMori-1" "$out/$2"
}
build aarch64-apple-darwin apple-m1
build x86_64-apple-darwin x86-64-v3
build x86_64-apple-darwin x86-64
# Rust has no name for Apple's "x86_64h" (Haswell and later): the number that
# says so is the byte at 8 of the program's header, 3 for any processor.
printf '\010' | dd of=$out/x86-64-v3 bs=1 seek=8 conv=notrunc 2> /dev/null
lipo -create -output $out/MoruMori-1 $out/apple-m1 $out/x86-64-v3 $out/x86-64
rm $out/apple-m1 $out/x86-64-v3 $out/x86-64
lipo -info $out/MoruMori-1
