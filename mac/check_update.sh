#!/bin/bash
# Checks the updater: a special build that installs updates from a folder without asking must
# refuse a tampered release, then replace itself with the real app and start it.
set -euo pipefail
cd "$(dirname "$0")/.."
real=target/mac/PresenceLoop.app
work=$(mktemp -d)
arch=$(uname -m)
swiftc -swift-version 5 -D PL_TEST -target "$arch-apple-macos13.0" -import-objc-header mac/core.h mac/*.swift \
  "target/${arch/arm64/aarch64}-apple-darwin/release/libpresenceloop_core.a" -o "$work/bin"
ditto "$real" "$work/PresenceLoop.app"
cp "$work/bin" "$work/PresenceLoop.app/Contents/MacOS/PresenceLoop"
codesign --force --sign - "$work/PresenceLoop.app"

mkdir -p "$work/r/latest/download" "$work/r/download/v99.0.0"
cp target/mac/PresenceLoop-mac.zip "$work/r/download/v99.0.0/"
export PL_RELEASES="file://$work/r"
exe=$work/PresenceLoop.app/Contents/MacOS/PresenceLoop

echo "99.0.0 $(printf '0%.0s' {1..64})" > "$work/r/latest/download/latest-mac.txt"
code=0; "$exe" --settings "$work/a.ini" || code=$?
[ $code = 3 ] || { echo "a tampered release was not refused (exit $code)"; exit 1; }
cmp "$exe" "$work/bin" 2>/dev/null || codesign --verify "$work/PresenceLoop.app"

echo "99.0.0 $(shasum -a 256 target/mac/PresenceLoop-mac.zip | cut -d' ' -f1)" > "$work/r/latest/download/latest-mac.txt"
"$exe" --settings "$work/a.ini"
cmp "$exe" "$real/Contents/MacOS/PresenceLoop"
codesign --verify --strict "$work/PresenceLoop.app"
sleep 3
pgrep -fl "$exe" || { echo "the new version didn't start"; exit 1; }
pkill -f "$exe"
echo "update OK"
