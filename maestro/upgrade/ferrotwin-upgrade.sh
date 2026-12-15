#!/usr/bin/env bash
# The store update from the hand-written Android app to the ferrotwin app (app/):
# the ferrotwin build installed over a phone the native build filled, as Play delivers it. Checks
# what a user keeps beyond the data upgrade.sh checks: the database rows, profile photo files,
# notification channels (same ids, the user's settings kept, no duplicates), runtime
# permissions, the active emergency's alarms and ongoing notification (re-armed without the app
# being opened), the PostHog identity, Auto Backup, and, unless WAIT_ALERT=0, the countdown's
# warning alert firing after the update (WAIT_STALE=1 also waits for the native build's leftover
# alarms to go off).
#
#   ferrotwin-upgrade.sh NATIVE.apk FERROTWIN.apk [OUT_DIR]
#
# Both APKs: the same package and signing key (release builds signed with the debug key are
# fine: app/docs/upgrade-android.md has the build commands), the ferrotwin one with the higher
# versionCode. The native app left the repository after d494e28; native-app.sh builds it from
# that commit. One emulator (ANDROID_SERIAL), Google APIs image (`adb root`). Snapshots of each
# stage (before, after-update, after-launch) and screenshots go to OUT_DIR (default
# /tmp/ferrotwin-upgrade). Runs every check, then exits non-zero if any failed.
#
# The native build fills the data through the UI (fill.yaml, fill-more.yaml), with the
# notification permission granted up front. fill-more.yaml leaves the emergency's screen, which
# arms its countdown alerts; nothing force-stops the app after that, since a force-stop
# cancels its alarms. verify-more.yaml then opens the ferrotwin build without force-stopping it,
# and verify.yaml (which does) runs last.

set -euo pipefail

HERE="$(cd "$(dirname "$0")" && pwd)"
ADB="${ANDROID_HOME:-$HOME/Android/Sdk}/platform-tools/adb"
# adb honors ANDROID_SERIAL but Maestro doesn't: without --device it takes whichever device it
# finds first, and with another emulator up it would clear that one's app (as capture.sh does).
MAESTRO=(maestro)
[ -n "${ANDROID_SERIAL:-}" ] && MAESTRO+=(--device "$ANDROID_SERIAL")
PKG=com.backtosafety.app
DATA="/data/data/$PKG"
DB="$DATA/files/SQLite/nijii.db"
OUT="${3:-/tmp/ferrotwin-upgrade}"
# The channel ids the native app creates (CountdownNotifications.channelId, CountdownService):
# a phone updated from it has these, with whatever the user set on them.
NATIVE_CHANNELS="emergency_countdown_expired emergency_countdown_warning emergency_ongoing"
# How long the countdown's warning comes after the search starts (nijii-core alerts).
WARNING_AFTER_S=600

[ $# -ge 2 ] || { sed -n '2,25p' "$0"; exit 2; }
native_apk="$1"
ferrotwin_apk="$2"
rm -rf "$OUT" && mkdir -p "$OUT"
failures=0
fail() { echo "FAIL: $*"; failures=$((failures + 1)); }
ok() { echo "ok:   $*"; }
# A difference the update brings that loses nothing the app needs, but someone should decide on.
note() { echo "note: $*"; }

"$ADB" root >/dev/null && "$ADB" wait-for-device
sdk="$("$ADB" shell getprop ro.build.version.sdk | tr -d '\r')"

# Everything the update could lose, into $OUT/<stage>/.
snapshot() {
  local dir="$OUT/$1"
  mkdir -p "$dir"
  "$ADB" shell "dumpsys package $PKG" >"$dir/package.txt"
  grep -m2 -E 'versionCode=|versionName=' "$dir/package.txt" | sed 's/^ *//' >"$dir/version.txt" || true
  # Runtime permissions granted, and the app ops that stand for permissions (exact alarms).
  sed -n '/runtime permissions:/,/^ *$/p' "$dir/package.txt" | grep 'granted=true' | sed 's/:.*//; s/^ *//' | sort -u >"$dir/granted.txt" || true
  sed -n '/requested permissions:/,/install permissions:/p' "$dir/package.txt" | grep -v 'permissions:' | sed 's/^ *//; s/:.*//' | sort -u >"$dir/requested.txt" || true
  "$ADB" shell "appops get $PKG" >"$dir/appops.txt" 2>&1 || true
  # The rows: every table, as SQL (the app may hold the database open; the WAL is read too).
  "$ADB" shell "sqlite3 $DB .dump" >"$dir/db.sql"
  "$ADB" shell "sqlite3 $DB \"select key, value from settings order by key;\"" >"$dir/settings.txt"
  # Files, with the photos' hashes; and shared preferences (Auto Backup's only domain, PostHog's
  # identity, ferrotwin's pending alerts).
  "$ADB" shell "ls -la $DATA/files $DATA/shared_prefs 2>&1" >"$dir/files.txt" || true  # no shared_prefs/ without a PostHog key
  "$ADB" shell "cd $DATA/files && sha256sum profile_photo_* 2>/dev/null" | sort >"$dir/photos.txt" || true
  "$ADB" shell "for f in $DATA/shared_prefs/*.xml; do echo \"== \$f\"; cat \"\$f\"; done 2>/dev/null" >"$dir/shared_prefs.txt" || true
  # Notification channels (id, importance, and what the user may change: the package's
  # Notification Preferences) and what's posted.
  "$ADB" shell "dumpsys notification --noredact" >"$dir/notification.txt"
  awk -v pkg="$PKG" '/AppSettings: / { inpkg = index($0, "AppSettings: " pkg " ") > 0; if (inpkg) print; next } inpkg && /NotificationChannel\{/' "$dir/notification.txt" >"$dir/channels-raw.txt"
  grep -o "NotificationChannel{mId='[^']*'" "$dir/channels-raw.txt" | sed "s/.*mId='//; s/'//" | grep -v '^miscellaneous$' | sort -u >"$dir/channels.txt" || true
  grep -E "NotificationRecord\(.*pkg=$PKG " "$dir/notification.txt" | grep -o 'id=[0-9-]* \|channel=[^ ]*' | paste -d' ' - - >"$dir/posted.txt" || true
  # Alarms set for the package, with the component each one targets.
  "$ADB" shell "dumpsys alarm" >"$dir/alarm.txt"
  grep -E "^ *tag=.*$PKG" "$dir/alarm.txt" | sed 's/^ *//' | sort >"$dir/alarms.txt" || true
  "$ADB" shell "dumpsys activity services $PKG" >"$dir/services.txt"
  "$ADB" exec-out screencap -p >"$dir/screen.png" 2>/dev/null || true
}

echo "== installing the native build, filling data (fill.yaml, fill-more.yaml)"
"$ADB" uninstall "$PKG" >/dev/null 2>&1 || true
"$ADB" install "$native_apk" >/dev/null
# As the user answering Allow on Home's prompt.
[ "$sdk" -ge 33 ] && "$ADB" shell pm grant "$PKG" android.permission.POST_NOTIFICATIONS
"${MAESTRO[@]}" test --no-ansi "$HERE/fill.yaml" >"$OUT/fill.log" 2>&1 || { echo "fill failed: $OUT/fill.log"; exit 1; }
"${MAESTRO[@]}" test --no-ansi "$HERE/fill-more.yaml" >"$OUT/fill-more.log" 2>&1 || { echo "fill-more failed: $OUT/fill-more.log"; exit 1; }
# Away from the app, as a user would be when Play updates it.
"$ADB" shell input keyevent KEYCODE_HOME
sleep 5
started_ms="$("$ADB" shell "sqlite3 $DB \"select value from settings where key='active_emergency';\"" | python3 -c '
import json, sys, datetime
s = json.load(sys.stdin)["startedAt"]
print(int(datetime.datetime.fromisoformat(s.replace("Z", "+00:00")).timestamp() * 1000))')"
snapshot before
echo "   $(cat "$OUT/before/version.txt" | tr '\n' ' ')"

echo "== installing the ferrotwin build over it (not opening it)"
"$ADB" install -r "$ferrotwin_apk" >/dev/null
# MY_PACKAGE_REPLACED reaches the new build's receivers within a few seconds.
sleep 15
snapshot after-update
echo "   $(cat "$OUT/after-update/version.txt" | tr '\n' ' ')"

echo "== opening it from the launcher (verify-more.yaml, no force-stop)"
"$ADB" shell monkey -p "$PKG" -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1
"${MAESTRO[@]}" test --no-ansi "$HERE/verify-more.yaml" >"$OUT/verify-more.log" 2>&1 && ok "verify-more.yaml: photo, 3 contacts, 2 places, onboarding not shown" \
  || fail "verify-more.yaml: $OUT/verify-more.log"
# The app's Home as the user sees it after the update: dark, as they set it (theme_preference).
"$ADB" exec-out screencap -p >"$OUT/ferrotwin-home.png"
luma="$(python3 -c 'import sys; from PIL import Image, ImageStat; print(int(ImageStat.Stat(Image.open(sys.argv[1]).convert("L")).mean[0]))' "$OUT/ferrotwin-home.png" 2>/dev/null || echo "?")"
"$ADB" shell input keyevent KEYCODE_HOME
sleep 5
snapshot after-launch

echo "== checks"
b="$OUT/before" u="$OUT/after-update" a="$OUT/after-launch"
# Rows: the database after the update and first launch is the one before, apart from
# settings, whose keys are checked one by one below (emergency_away_from moves with the app's
# comings and goings).
if diff <(grep -v '^INSERT INTO settings' "$b/db.sql") <(grep -v '^INSERT INTO settings' "$a/db.sql") >"$OUT/db.diff"; then
  ok "database rows (every table but settings) unchanged: $(grep -c '^INSERT' "$a/db.sql") rows"
else
  fail "database rows changed: $OUT/db.diff"
fi
case "$luma" in
  \?) note "no Python PIL: the theme isn't checked on screen ($OUT/ferrotwin-home.png)" ;;
  *) [ "$luma" -lt 100 ] && ok "Home shows dark (mean luminance $luma/255, ferrotwin-home.png)" || fail "Home isn't dark (mean luminance $luma/255, $OUT/ferrotwin-home.png)" ;;
esac
for key in device_id theme_preference language_preference notifications_prompted active_emergency; do
  before_v="$(grep "^$key|" "$b/settings.txt" || true)" after_v="$(grep "^$key|" "$a/settings.txt" || true)"
  [ "$before_v" = "$after_v" ] && ok "setting $key kept${before_v:+: ${before_v#*|}}" || fail "setting $key: '$before_v' -> '$after_v'"
done
if [ -s "$b/photos.txt" ] && diff -q "$b/photos.txt" "$a/photos.txt" >/dev/null; then
  ok "profile photo files kept: $(awk '{print $2}' "$a/photos.txt" | tr '\n' ' ')"
else
  fail "profile photo files: before $(wc -l <"$b/photos.txt"), after $(wc -l <"$a/photos.txt")"
fi
# Channels: none of the user's goes missing or changes, and none appears that the native app
# doesn't have (a renamed id leaves the old one, with the user's settings, behind as a duplicate).
missing="$(comm -23 "$b/channels.txt" "$a/channels.txt" | tr '\n' ' ')"
extra="$(comm -13 <(tr ' ' '\n' <<<"$NATIVE_CHANNELS" | sort) "$a/channels.txt" | tr '\n' ' ')"
[ -z "$missing" ] && ok "channels before ($(tr '\n' ' ' <"$b/channels.txt")) all still there" || fail "channels gone after the update: $missing"
[ -z "$extra" ] && ok "no channel the native app doesn't have" || fail "channels the native app doesn't have (duplicates or orphans in Settings): $extra"
for id in $(cat "$b/channels.txt"); do
  before_c="$(grep -o "NotificationChannel{mId='$id'[^}]*" "$b/channels-raw.txt" | grep -o "mImportance=[0-9]*\|mVibrationEnabled=[a-z]*\|mUserLockedFields=[0-9]*" | tr '\n' ' ')"
  after_c="$(grep -o "NotificationChannel{mId='$id'[^}]*" "$a/channels-raw.txt" | grep -o "mImportance=[0-9]*\|mVibrationEnabled=[a-z]*\|mUserLockedFields=[0-9]*" | tr '\n' ' ')"
  [ "$before_c" = "$after_c" ] && ok "channel $id unchanged ($after_c)" || fail "channel $id: $before_c -> $after_c"
done
# Permissions: what the user granted stays granted.
lost="$(comm -23 "$b/granted.txt" "$a/granted.txt" | tr '\n' ' ')"
[ -z "$lost" ] && ok "runtime permissions kept: $(tr '\n' ' ' <"$a/granted.txt")" || fail "permissions lost: $lost"
echo "      requested only by the native build: $(comm -23 "$b/requested.txt" "$a/requested.txt" | tr '\n' ' ')"
echo "      requested only by the ferrotwin build: $(comm -13 "$b/requested.txt" "$a/requested.txt" | tr '\n' ' ')"
echo "      exact alarms: before '$(grep SCHEDULE_EXACT_ALARM "$b/appops.txt" || echo none)', after '$(grep SCHEDULE_EXACT_ALARM "$a/appops.txt" || echo none)'"
# Analytics: both builds use PostHog's Android SDK, whose identity is in shared preferences under
# the key's name; the device_id setting is the distinct id both identify with.
for field in distinctId anonymousId; do
  # `|| true`: with pipefail, a build without a key (no prefs file) would end the script here.
  before_v="$(grep -ho "name=\"$field\">[^<]*" "$b/shared_prefs.txt" | head -1 || true)"
  after_v="$(grep -ho "name=\"$field\">[^<]*" "$a/shared_prefs.txt" | head -1 || true)"
  if [ -z "$before_v" ]; then note "no PostHog $field before (a build without POSTHOG_KEY sets up no PostHog)"
  elif [ "$before_v" = "$after_v" ]; then ok "PostHog $field kept: ${after_v#*>}"
  else fail "PostHog $field: '${before_v#*>}' -> '${after_v#*>}'"; fi
done
backup_b="$(grep -c 'pkgFlags=.*ALLOW_BACKUP' "$b/package.txt" || true)" backup_a="$(grep -c 'pkgFlags=.*ALLOW_BACKUP' "$a/package.txt" || true)"
[ "$backup_b" = "$backup_a" ] && ok "Auto Backup unchanged (allowBackup: $([ "$backup_a" = 1 ] && echo on || echo off))" \
  || note "Auto Backup: allowBackup $([ "$backup_b" = 1 ] && echo on || echo off) before, $([ "$backup_a" = 1 ] && echo on || echo off) after"
# Alarms: the native build's point at its own receivers, which the ferrotwin build doesn't have.
stale="$(grep -c "$PKG/\.emergency\.\|$PKG/com\.backtosafety\.app\.emergency\." "$a/alarms.txt" || true)"
echo "      alarms before: $(wc -l <"$b/alarms.txt"), after the update: $(wc -l <"$u/alarms.txt"), after launch: $(wc -l <"$a/alarms.txt")"
[ "$stale" = 0 ] || note "$stale alarm(s) the native build set still target its receivers, which the ferrotwin build doesn't have"
grep -q 'dev.ferrotwin.notifications.AlarmReceiver' "$u/alarms.txt" \
  && ok "the ferrotwin build armed its alerts on MY_PACKAGE_REPLACED, before being opened" \
  || fail "no ferrotwin alarm after the update until the app is opened ($u/alarms.txt)"
grep -q 'dev.ferrotwin.notifications.AlarmReceiver' "$a/alarms.txt" && ok "alerts armed after the first launch" || fail "no ferrotwin alarm after the first launch"
grep -q 'OngoingService' "$u/services.txt" && ok "ongoing countdown back after the update, before being opened" || fail "no ongoing countdown after the update until the app is opened"
grep -q 'OngoingService' "$a/services.txt" && ok "ongoing countdown after the first launch" || fail "no ongoing countdown after the first launch"

if [ "${WAIT_ALERT:-1}" = 1 ]; then
  due_ms=$((started_ms + WARNING_AFTER_S * 1000))
  now_ms=$(($("$ADB" shell date +%s | tr -d '\r') * 1000))
  echo "== waiting for the countdown's warning ($(((due_ms - now_ms) / 1000)) s from now; WAIT_ALERT=0 skips)"
  fired=""
  for _ in $(seq 1 $(((due_ms - now_ms) / 10000 + 18))); do
    if "$ADB" shell "dumpsys notification --noredact" | grep -E "NotificationRecord\(.*pkg=$PKG .*channel=emergency_countdown_warning" -q; then fired=1; break; fi
    sleep 10
  done
  snapshot alert
  [ -n "$fired" ] && ok "warning alert posted on emergency_countdown_warning at $("$ADB" shell date +%T | tr -d '\r') (due $(date -d @$((due_ms / 1000)) +%T))" \
    || fail "no warning alert within 3 min of its time"
fi

# The native build's leftover alarms going off: a broadcast to a class that's gone, which must not
# crash the app (it can't post anything either). They're inexact, so this can take until well past
# the expiry; WAIT_STALE=1 waits for them (up to 15 minutes after the warning).
if [ "${WAIT_STALE:-0}" = 1 ] && [ "$stale" != 0 ]; then
  echo "== waiting for the native build's leftover alarms to go off"
  "$ADB" logcat -c || true
  for _ in $(seq 1 90); do
    "$ADB" shell dumpsys alarm | grep -qE "^ *tag=.*$PKG/\.emergency\." || break
    sleep 10
  done
  snapshot stale
  "$ADB" logcat -d -b all >"$OUT/stale/logcat.txt" || true
  if grep -q "tag=.*$PKG/\.emergency\." "$OUT/stale/alarms.txt"; then
    note "the native build's alarms hadn't gone off after 15 minutes"
  elif grep -E "am_crash|FATAL EXCEPTION" -A3 "$OUT/stale/logcat.txt" | grep -q "$PKG"; then
    fail "the app crashed when the native build's alarms went off ($OUT/stale/logcat.txt)"
  else
    ok "the native build's alarms went off without effect (no crash; posted: $(tr '\n' ' ' <"$OUT/stale/posted.txt"))"
  fi
fi

"${MAESTRO[@]}" test --no-ansi "$HERE/verify.yaml" >"$OUT/verify.log" 2>&1 && ok "verify.yaml: the data upgrade.sh checks" || fail "verify.yaml: $OUT/verify.log"

echo "snapshots: $OUT"
[ "$failures" = 0 ] && echo "ferrotwin upgrade ok" || { echo "$failures check(s) failed"; exit 1; }
