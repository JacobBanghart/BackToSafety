#!/usr/bin/env bash
# Builds the app (twinui/) as the harness runs it: Debug, for the simulator, unsigned. Debuggable
# builds have the test seams on (backtosafety://debug/clock links). Prints the .app path. Needs a
# Mac with Xcode, XcodeGen (brew install xcodegen) and the repo's mise tools (Rust with the iOS
# targets). Plain bash 3 (macOS's /bin/bash).

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
"$ROOT/twinui/scripts/twinui" build ios >&2
# xcodebuild puts it in Xcode's DerivedData (the generated project is named after the crate);
# the newest one is this build's.
app="$(find "$HOME/Library/Developer/Xcode/DerivedData" -mindepth 5 -maxdepth 5 -type d \
  -path "*/Build/Products/Debug-iphonesimulator/*.app" -exec ls -dt {} + | head -1)"
[ -n "$app" ] || { echo "build-ios.sh: no .app built" >&2; exit 1; }
echo "$app"
