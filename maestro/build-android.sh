#!/usr/bin/env bash
# Builds the app (twinui/) as the harness runs it: a debug APK for this machine's emulator ABI.
# Debuggable builds have the test seams on (backtosafety://debug/clock links). Prints the APK path.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
case "$(uname -m)" in aarch64 | arm64) abi=arm64-v8a ;; *) abi=x86_64 ;; esac
# Queued like every heavy build (scripts/heavy.sh).
"$ROOT/scripts/heavy.sh" "$ROOT/twinui/scripts/twinui" build android --abis "$abi" >&2
echo "$ROOT/twinui/target/twinui/nijii/android/app/build/outputs/apk/debug/app-debug.apk"
