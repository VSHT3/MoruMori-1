#!/usr/bin/env bash
# engine.sh FOLDER: the engine as FOLDER/libmorumori.a for one Apple platform,
# named as Xcode does: PLATFORM_NAME=iphoneos ARCHS=arm64. Called by the project.
set -euo pipefail
out=$1
cd "$(dirname "$0")/.."
# Xcode's variables are for the phone and would confuse the small program that
# cargo first builds for the Mac (build.rs), so it does not see them.
clean() { env -i HOME="$HOME" PATH="$HOME/.cargo/bin:/opt/homebrew/opt/rustup/bin:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:$PATH" ${DEVELOPER_DIR:+DEVELOPER_DIR="$DEVELOPER_DIR"} "$@"; }
libs=()
for arch in $ARCHS; do
  # The oldest processor that runs the systems named in project.yml.
  case $PLATFORM_NAME-$arch in
    iphoneos-arm64)          target=aarch64-apple-ios          cpu=apple-a10 ;;
    iphonesimulator-arm64)   target=aarch64-apple-ios-sim      cpu=apple-m1 ;;
    iphonesimulator-x86_64)  target=x86_64-apple-ios           cpu=x86-64-v3 ;;
    appletvos-arm64)         target=aarch64-apple-tvos         cpu=apple-a8 ;;
    appletvsimulator-arm64)  target=aarch64-apple-tvos-sim     cpu=apple-m1 ;;
    appletvsimulator-x86_64) target=x86_64-apple-tvos          cpu=x86-64-v3 ;;
    watchos-arm64)           target=aarch64-apple-watchos      cpu=apple-s9 ;;
    watchos-arm64_32)        target=arm64_32-apple-watchos     cpu=apple-s4 ;;
    watchsimulator-arm64)    target=aarch64-apple-watchos-sim  cpu=apple-m1 ;;
    watchsimulator-x86_64)   target=x86_64-apple-watchos-sim   cpu=x86-64-v3 ;;
    xros-arm64)              target=aarch64-apple-visionos     cpu=apple-m2 ;;
    xrsimulator-arm64)       target=aarch64-apple-visionos-sim cpu=apple-m1 ;;
    *) echo "error: no engine for $PLATFORM_NAME on $arch" >&2; exit 1 ;;
  esac
  build=(cargo build)
  if [[ $'\n'$(clean rustup target list) == *$'\n'"$target"* ]]; then
    clean rustup target add "$target"
  else
    # Rust has no ready standard library for this one; nightly builds it.
    clean rustup toolchain install nightly --profile minimal --component rust-src
    build=(cargo +nightly build -Zbuild-std=std,panic_abort)
  fi
  clean RUSTFLAGS="-C target-cpu=$cpu" "${build[@]}" --release --locked --features library --example morumori --target "$target"
  libs+=("target/$target/release/examples/libmorumori.a")
done
mkdir -p "$out"
lipo -create "${libs[@]}" -output "$out/libmorumori.a"
