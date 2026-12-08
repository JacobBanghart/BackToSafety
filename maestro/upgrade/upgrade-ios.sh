#!/usr/bin/env bash
# L5 upgrade test on the iOS simulator: a new build installs over an old one (same
# bundle ID, so the data container stays) and must read its data.
#
#   upgrade-ios.sh install-over OLD.app NEW.app   fill data with OLD, install NEW over it, verify
#
# Runs on the Mac. SIM_UDID picks the simulator (default: the first booted nijii-* one).
# The database lives at Documents/SQLite/nijii.db (where the RN app's expo-sqlite kept it), which is where
# the app opens it. Plain bash 3 (macOS's /bin/bash).
#
# EVIDENCE=<dir> also keeps, before and after the new build is installed: the database's data
# tables, every file in the data container, and a screenshot; and the Maestro logs. Data rows
# (profile, contacts, places, onboarding, incidents, safety checks) must come through unchanged.
#
# Before the new build goes in, a profile photo is planted as an older install leaves it: the file
# in Documents, and its URI under another container's path (an App Store update moves the data
# container, so the apps find the photo by its file name; spec/storage.md).

set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
PKG=com.backtosafety.app
U="${SIM_UDID:-$(xcrun simctl list devices | grep -E 'nijii-[0-9]+ .*Booted' | grep -oE '[0-9A-F-]{36}' | head -1)}"
[ -n "$U" ] || { echo "no booted simulator" >&2; exit 2; }

container() { xcrun simctl get_app_container "$U" "$PKG" data; }

settings() {
  sqlite3 "$(container)/Documents/SQLite/nijii.db" "select key, value from settings where key in ('device_id','theme_preference','active_emergency') order by key;"
}

LOGS="${EVIDENCE:-/tmp}"
mkdir -p "$LOGS"

# The user's data, table by table, in a stable order. Settings are checked by key above (the
# app's launch bookkeeping legitimately changes others); the full table is in the evidence.
data_rows() {
  local db table
  db="$(container)/Documents/SQLite/nijii.db"
  for table in profile contacts destinations onboarding incidents safety_checks; do
    echo "== $table"
    sqlite3 -header "$db" "select * from $table order by 1;" 2>&1
  done
}

snapshot() { # snapshot <name>
  [ -n "${EVIDENCE:-}" ] || return 0
  local dir="$EVIDENCE/$1" data
  mkdir -p "$dir"
  data="$(container)"
  sqlite3 "$data/Documents/SQLite/nijii.db" .dump >"$dir/nijii.sql" 2>&1 || true
  data_rows >"$dir/data-rows.txt"
  (cd "$data" && find . -type f | sort) >"$dir/container-files.txt"
  for plist in "$data"/Library/Preferences/*.plist; do
    [ -f "$plist" ] && plutil -p "$plist" >"$dir/prefs-$(basename "$plist").txt" 2>&1 || true
  done
  xcrun simctl io "$U" screenshot "$dir/screen.png" >/dev/null 2>&1 || true
}

# A photo as an older install left it (see above): a JPEG in Documents, its URI under another
# container's path.
plant_photo() {
  local docs name="profile_photo_1700000000000.jpg"
  docs="$(container)/Documents"
  # Any small real JPEG: the simulator's own wallpaper thumbnails vary, so make one.
  python3 - "$docs/$name" <<'JPEG'
import base64, sys
# A 1x1 white JPEG.
open(sys.argv[1], "wb").write(base64.b64decode(
    "/9j/4AAQSkZJRgABAQEASABIAAD/2wBDAP//////////////////////////////////////////////////////////////////////////////////////2wBDAf//////////////////////////////////////////////////////////////////////////////////////wAARCAABAAEDASIAAhEBAxEB/8QAFQABAQAAAAAAAAAAAAAAAAAAAAP/xAAUEAEAAAAAAAAAAAAAAAAAAAAA/8QAFAEBAAAAAAAAAAAAAAAAAAAAAP/EABQRAQAAAAAAAAAAAAAAAAAAAAD/2gAMAwEAAhEDEQA/AKAA/9k="))
JPEG
  sqlite3 "$docs/SQLite/nijii.db" \
    "update profile set photo_uri = 'file:///var/mobile/Containers/Data/Application/00000000-0000-0000-0000-000000000000/Documents/$name';"
}

case "${1:-}" in
  install-over)
    xcrun simctl uninstall "$U" "$PKG" >/dev/null 2>&1 || true
    xcrun simctl install "$U" "$2"
    maestro --device "$U" test --no-ansi "$HERE/fill.yaml" >"$LOGS/upgrade-fill.log" 2>&1 ||
      { echo "fill failed: $LOGS/upgrade-fill.log"; exit 1; }
    sleep 2 # the app saves the last tap asynchronously; let it land before the app is killed
    xcrun simctl terminate "$U" "$PKG" >/dev/null 2>&1 || true
    plant_photo
    snapshot before
    before="$(settings)"
    rows_before="$(data_rows)"
    xcrun simctl install "$U" "$3"
    # The first launch of the new build, before the flow touches anything.
    xcrun simctl launch "$U" "$PKG" >/dev/null && sleep 5
    snapshot first-launch
    xcrun simctl terminate "$U" "$PKG" >/dev/null 2>&1 || true
    maestro --device "$U" test --no-ansi "$HERE/verify.yaml" >"$LOGS/upgrade-verify.log" 2>&1 ||
      { snapshot after-failure; echo "verify failed: $LOGS/upgrade-verify.log"; exit 1; }
    snapshot after
    after="$(settings)"
    if [ "$before" != "$after" ]; then
      echo "settings changed across the upgrade:"; diff <(echo "$before") <(echo "$after") || true; exit 1
    fi
    rows_after="$(data_rows)"
    if [ "$rows_before" != "$rows_after" ]; then
      echo "data changed across the upgrade:"; diff <(echo "$rows_before") <(echo "$rows_after") || true; exit 1
    fi
    test -f "$(container)/Documents/profile_photo_1700000000000.jpg" || { echo "the profile photo file is gone"; exit 1; }
    echo "upgrade ok: data and settings (device_id, theme, active emergency) survived"
    ;;
  *)
    sed -n '2,9p' "$0"; exit 2 ;;
esac
