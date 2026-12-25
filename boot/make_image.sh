#!/usr/bin/env bash
# make_image.sh [OUT]
#
# Builds the programs for computers without an operating system and the picture
# of a USB stick that starts them, in the folder OUT (default: target/boot):
#
#   EFI/BOOT/BOOTX64.EFI    PC with a 64-bit processor (carries a twin for AVX2)
#   EFI/BOOT/BOOTAA64.EFI   computer with a 64-bit ARM processor and UEFI
#   MoruMori-1-boot.img     both on a stick
#
# It writes these files and nothing else, never to a device. boot/README.md
# says how they get onto a stick.
#
# Needs Rust with its library's source (rustup component add rust-src) and
# Python 3. The library is built along, because the one that comes with Rust
# for UEFI is made for kernels: without the processor's registers for numbers
# of all widths, which the network lives on. TARGET_DIR says where to build.
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=${1:-target/boot}
BUILD=${TARGET_DIR:-target/uefi}
mkdir -p "$OUT/EFI/BOOT" "$BUILD"
OUT=$(cd "$OUT" && pwd) BUILD=$(cd "$BUILD" && pwd)
[[ -d $(rustc --print sysroot)/lib/rustlib/src/rust/library ]] || {
  echo "The source of Rust's own library is missing. It comes from Rust itself (https://rustup.rs): rustup component add rust-src" >&2
  exit 1
}

build() { # processor family, processor
  echo "== $1, $2"
  # A stable compiler builds its library only when told so.
  RUSTC_BOOTSTRAP=1 RUSTFLAGS="-C target-cpu=$2 --remap-path-prefix=$HOME=~" cargo build --release \
    -Z build-std=std,panic_abort -Z json-target-spec \
    --target "boot/$1-morumori-uefi.json" --target-dir "$BUILD/$2"
  made=$BUILD/$2/$1-morumori-uefi/release/MoruMori-1.efi
}

build x86_64 x86-64-v3
MORUMORI_BOOT_TWIN=$made build x86_64 x86-64
cp "$made" "$OUT/EFI/BOOT/BOOTX64.EFI"
build aarch64 generic
cp "$made" "$OUT/EFI/BOOT/BOOTAA64.EFI"
python3 boot/image.py "$OUT/MoruMori-1-boot.img" \
  EFI/BOOT/BOOTX64.EFI="$OUT/EFI/BOOT/BOOTX64.EFI" EFI/BOOT/BOOTAA64.EFI="$OUT/EFI/BOOT/BOOTAA64.EFI"
ls -l "$OUT/EFI/BOOT" "$OUT"/*.img
