#!/bin/bash
# Builds PresenceLoop.app for Apple silicon and Intel, and PresenceLoop-mac.zip.
# Needs Rust and Xcode's command line tools. Extra arguments go to the Swift compiler.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=13.0
version=$(sed -n 's/^version = "\([0-9.]*\)"$/\1/p' Cargo.toml | head -1)
out=target/mac
app=$out/PresenceLoop.app
mkdir -p "$out"
rm -rf "${app:?}"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"

for arch in arm64 x86_64; do
  target=${arch/arm64/aarch64}-apple-darwin
  rustup target add "$target"
  cargo rustc --locked --release --lib --crate-type staticlib --target "$target"
  swiftc -O -swift-version 5 -target "$arch-apple-macos13.0" -import-objc-header mac/core.h "$@" \
    mac/*.swift "target/$target/release/libpresenceloop_core.a" -o "$out/PresenceLoop-$arch"
done
lipo -create "$out/PresenceLoop-arm64" "$out/PresenceLoop-x86_64" -output "$app/Contents/MacOS/PresenceLoop"
strip -x "$app/Contents/MacOS/PresenceLoop"
sed "s/VERSION/$version/" mac/Info.plist > "$app/Contents/Info.plist"
cp mac/AppIcon.icns "$app/Contents/Resources/"
# An ad-hoc signature: enough to run on Apple silicon, but not an identity Apple has verified.
codesign --force --sign - "$app"
codesign --verify --strict "$app"
ditto -c -k --keepParent "$app" "$out/PresenceLoop-mac.zip"
ls -l "$out/PresenceLoop-mac.zip" "$app/Contents/MacOS/PresenceLoop"
