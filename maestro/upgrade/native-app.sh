#!/usr/bin/env bash
# The hand-written native app, the "before" side of the store-update tests (ferrotwin-upgrade.sh,
# upgrade-ios.sh). It was removed from the repository after d494e28, the last commit with android/
# (Compose) and ios/ (SwiftUI), so this builds that commit's app in a temporary git worktree,
# copies the result out, and removes the worktree.
#
#   native-app.sh android OUT.apk   the release APK as shipped (R8 on), signed with the debug key
#   native-app.sh ios OUT_DIR       the Release .app for the arm64 simulator, unsigned, with test
#                                   seams (d494e28's maestro/build-ios.sh); prints its path
#
# Needs what that commit's README lists: Java, the Android SDK and NDK, Rust with the Android
# targets and cargo-ndk (android); a Mac with Xcode, XcodeGen and Rust with the iOS targets (ios).
# mise provides the tools from that commit's mise.toml. A clone without the commit (a shallow CI
# checkout) fetches it first. Plain bash 3 (macOS's /bin/bash).

set -euo pipefail

REV=d494e28155fcf16c804fe4b792d30579de66c23c
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
platform="${1:-}"
out="${2:-}"
case "$platform" in android | ios) ;; *) sed -n '2,14p' "$0" >&2; exit 2 ;; esac
[ -n "$out" ] || { sed -n '2,14p' "$0" >&2; exit 2; }

git -C "$ROOT" cat-file -e "$REV^{commit}" 2>/dev/null || git -C "$ROOT" fetch -q --depth 1 origin "$REV"
src="$(mktemp -d "${TMPDIR:-/tmp}/nijii-native.XXXXXX")"
cleanup() { git -C "$ROOT" worktree remove --force "$src" >/dev/null 2>&1 || rm -rf "$src"; }
trap cleanup EXIT
git -C "$ROOT" worktree add -q --detach "$src" "$REV"
mise trust -q "$src" >&2
# The linters that commit's mise.toml still lists aren't needed to build.
export MISE_DISABLE_TOOLS="${MISE_DISABLE_TOOLS:+$MISE_DISABLE_TOOLS,}ktlint,swiftformat"

case "$platform" in
  android)
    # Queued like every heavy build (that commit's scripts/heavy.sh); Gradle builds the Rust core.
    (cd "$src/android" && mise exec -- ../scripts/heavy.sh ./gradlew --no-daemon :app:assembleRelease --console=plain -q) >&2
    mkdir -p "$(dirname "$out")"
    cp "$src/android/app/build/outputs/apk/release/app-release.apk" "$out"
    echo "$out"
    ;;
  ios)
    app="$(cd "$src" && mise exec -- maestro/build-ios.sh)"
    mkdir -p "$out"
    rm -rf "${out:?}/$(basename "$app")"
    cp -R "$app" "$out/"
    echo "$out/$(basename "$app")"
    ;;
esac
