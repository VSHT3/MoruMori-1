#!/usr/bin/env bash
# build.sh [iphone|watch|tv|vision]: the app for the simulator (default iphone).
# Leaves it in apple/build/ and the project for Xcode in apple/MoruMori.xcodeproj.
# Needs Xcode, Rust (rustup.rs) and XcodeGen (brew install xcodegen).
set -euo pipefail
cd "$(dirname "$0")"
case ${1:-iphone} in
  iphone) scheme=MoruMori platform=iphonesimulator system=iOS ;;
  vision) scheme=MoruMori platform=xrsimulator system=visionOS ;;
  watch)  scheme=Watch platform=watchsimulator system=watchOS ;;
  tv)     scheme=TV platform=appletvsimulator system=tvOS ;;
  *) sed -n '2,4s/^# //p' "$0" >&2; exit 2 ;;
esac
command -v xcodegen >/dev/null || { echo "XcodeGen is missing: brew install xcodegen" >&2; exit 1; }
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' ../Cargo.toml) xcodegen generate --quiet
xcodebuild -quiet -project MoruMori.xcodeproj -scheme $scheme -destination "generic/platform=$system Simulator" -configuration Release \
  -derivedDataPath build/work ARCHS="$(uname -m)" CODE_SIGNING_ALLOWED=NO build
rm -rf "build/$platform"
cp -R "build/work/Build/Products/Release-$platform" "build/$platform"
echo "apple/build/$platform/MoruMori.app"
echo "To run it: open the Simulator, then"
echo "  xcrun simctl install booted apple/build/$platform/MoruMori.app"
echo "  xcrun simctl launch booted io.github.vsht3.morumori"
