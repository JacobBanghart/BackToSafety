#!/usr/bin/env bash
# Runs Maestro flows spread over every running device of one platform (round-robin), and
# prints one line per flow plus the first lines of each failure. Exits 1 if any flow failed.
# Plain bash 3 (macOS's /bin/bash).
#
#   maestro/run-flows.sh android|ios [flow.yaml ...]   (default: maestro/flows/*.yaml)

set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
platform="${1:?android or ios}"
shift
flows=("$@")
[ ${#flows[@]} -gt 0 ] || flows=("$HERE"/flows/*.yaml)

case "$platform" in
  android) devices=($("${ANDROID_HOME:-$HOME/Android/Sdk}/platform-tools/adb" devices | awk '/^emulator-[0-9]+\tdevice$/ {print $1}')) ;;
  ios) devices=($(xcrun simctl list devices | grep -E 'nijii-[0-9]+ .*Booted' | grep -oE '[0-9A-F-]{36}')) ;;
  *) echo "platform: android or ios" >&2; exit 2 ;;
esac
[ ${#devices[@]} -gt 0 ] || { echo "no $platform devices running" >&2; exit 2; }

OUT="${FLOWS_OUT:-/tmp/nijii-flows}"
rm -rf "$OUT" && mkdir -p "$OUT" && : >"$OUT/summary"
for n in "${!devices[@]}"; do
  (
    for i in "${!flows[@]}"; do
      [ $((i % ${#devices[@]})) -eq "$n" ] || continue
      name="$(basename "${flows[$i]}" .yaml)"
      if maestro --device "${devices[$n]}" test --no-ansi "${flows[$i]}" --test-output-dir "$OUT/$name" >"$OUT/$name.log" 2>&1; then
        echo "ok   $name" >>"$OUT/summary"
      else
        echo "FAIL $name ($OUT/$name.log)" >>"$OUT/summary"
      fi
    done
  ) &
done
wait
sort "$OUT/summary"
# Pass or fail comes from maestro's exit code (the summary's "ok" lines), not from grepping the
# logs: a step that fails inside a retry: block (e.g. subflows/onboard.yaml) logs FAILED, and then
# the flow passes. A flow with no "ok" line, failed or never run, fails the run.
failed=0
for f in "${flows[@]}"; do
  name="$(basename "$f" .yaml)"
  grep -Fqx "ok   $name" "$OUT/summary" && continue
  failed=1
  echo "== $name"
  grep -E "FAILED|not found|Assertion is" "$OUT/$name.log" 2>/dev/null | head -3 || true
done
exit $failed
