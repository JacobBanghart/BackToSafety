# Maestro harness

The device side of the app's checks (it began as the device side of `docs/history/PARITY_PLAN.md`).
The same YAML drives the app on Android and on iOS, so it selects **only by testID**
(`spec/testids.json`), never by coordinates. It matches visible text only where the text is the
thing being tested.

The app is `app/`. Its own runner, `app/scripts/flows`, runs the 14 flows in `flows/` one at a
time, each on a fresh emulator (`PORT=5580 app/scripts/flows`; results in
`app/target/flows/results.md`). The scripts below run them, the captures and the gestures across
several devices.

## Setup

The `mise` tasks in the main README (`android:flows`, `android:fidelity`, `ios:flows`,
`ios:fidelity`) wrap everything below; use them unless you need one step on its own. The
Android SDK and Maestro come from `mise.toml`, and `start-emulator.sh` creates its
`nijii-pixel7` emulator (API 36, 4 GB) the first time. Linux needs `/dev/kvm` usable. iOS needs the Mac with Xcode and XcodeGen.

## Running

```sh
APK="$(maestro/build-android.sh)"               # the app's debug APK (debuggable: test seams on)
maestro/start-emulator.sh 4 "$APK"              # 4 fresh headless emulators, app installed
maestro test --shard-split 4 maestro/flows/    # L3 behaviour flows, spread over the emulators
maestro/capture-parallel.sh /tmp/captures       # L4: every state × light/dark/large-text, sharded
MODES=large-text maestro/capture-parallel.sh /tmp/captures home   # just some modes and states
python3 maestro/compare_screens.py /tmp/captures/light spec/goldens/android/light
maestro/stop-emulators.sh                       # always: emulator host memory grows per screenshot
maestro/upgrade/upgrade.sh install-over OLD.apk NEW.apk   # L5 (one emulator)
maestro/upgrade/native-app.sh android /tmp/native.apk  # the native app, from d494e28 (the last commit with android/)
maestro/upgrade/ferrotwin-upgrade.sh NATIVE.apk FERROTWIN.apk  # the store update from it to app/ (app/docs/upgrade-android.md)
maestro/gestures/reorder.sh                     # drag-to-reorder (adb draganddrop; one emulator)
python3 maestro/sync_features.py                # after adding a flow
python3 maestro/fidelity.py /tmp/captures        # vs the goldens (tier 2 ratchet: pixels + layout)
```

iOS runs on the Mac (`ssh "$NIJII_MAC"`, plain bash 3):

```sh
maestro/build-ios.sh                            # the app, Debug simulator build (test seams on)
maestro/start-simulator.sh 6 APP                # 6 "nijii-N" iPhone 17 Pro simulators, app installed
maestro/capture-parallel-ios.sh /tmp/captures   # every state x light/dark/large-text
python3 maestro/fidelity.py /tmp/captures --platform ios
maestro/gestures/reorder-ios.sh                 # drag-to-reorder (an XCUITest bundle drives the drag)
maestro/upgrade/native-app.sh ios /tmp/old       # the native app, from d494e28 (the last commit with ios/)
maestro/upgrade/upgrade-ios.sh install-over OLD.app NEW.app   # CI: .github/workflows/upgrade-ios.yml
```

Overlapping `maestro hierarchy` calls on different simulators all answer with one
simulator's tree, so the parallel capture takes turns reading layouts.

A full capture is 17 states × 3 modes. On 4 emulators that's about 12 minutes; serially it's
about 45. Emulators use `-gpu guest` (software rendering inside Android). Two full runs were
byte-identical at zero tolerance, apart from the system bars, which the comparer ignores.
`-gpu swiftshader_indirect` was just as stable but leaked about 15 GB of host memory per hour.

## Conventions

- **Header.** Every flow starts with `# Features: <ids from spec/features.json>`;
  `sync_features.py` turns those into coverage and lowers the ratchet.
- **Assert persistence.** Flows check what survives `stopApp` + `launchApp`, not only the screen.
- **Leave the app gently.** To come back from the dialer or SMS app the way a person would,
  use `launchApp: { stopApp: false }`. A plain `launchApp` force-stops the app and can race its writes.
- **Freeze time.** `subflows/freeze-clock.yaml` before anything time-dependent, so
  countdowns and times are identical in every capture. `backtosafety://debug/clock?advance=<s>`
  moves time forward. Both work only in builds with test seams.
- **Scroll before acting.** Elements below the fold need `scrollUntilVisible` first.
  Scroll back up before asserting on something near the top.
- **Dismiss the keyboard with `subflows/hide-keyboard.yaml`**, not `hideKeyboard`: iOS has no
  system dismiss, so on iOS it drags the form down (F-40).
- **F-27.** The first tap after a fresh launch is sometimes dropped, so onboarding retries it.

## Goldens

`spec/goldens/` are screenshots and layouts of the React Native app the native apps replaced
(captured with test seams before it was removed, 2026-10-09). The native apps were held to them
by `fidelity.py`, and its marks (`spec/fidelity/`) were last set from them (d494e28). The app
was compared with the native apps screen by screen instead (`app/docs/parity-audit.md`,
`app/docs/comparisons/`) and hasn't been held to these marks yet: the first `android:fidelity`
run on it re-blesses them from the app (`fidelity.py --update`), in its own commit. A deliberate
visual change re-blesses them the same way.
