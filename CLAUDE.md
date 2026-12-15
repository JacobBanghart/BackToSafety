# nijii-app (Back to Safety)

One app on one Rust core: `app/` is every screen as a Rust `screen!` on
[ferrotwin](https://github.com/JacobBanghart/ferrotwin), whose CLI generates the Jetpack Compose
(Android) and SwiftUI (iOS) projects, on `core/`. See `docs/ARCHITECTURE.md`, and
`docs/decisions/rust-core.md` for why the core is Rust. The hand-written native apps it replaced
(`android/`, `ios/`) were removed after d494e28; comments citing their files point there.

## Contracts

A user-visible change lands in `app/src`, and logic goes in `core/` rather than in a screen.
What the app is held to lives in `spec/`:

- New or renamed testIDs: `spec/testids.json`, then `python3 spec/check.py` (it reads `app/src`).
- Analytics events: `spec/analytics-events.json` (`AnalyticsEvent` is generated from it;
  `app/tests/analytics_parity.rs` checks the app and the core send exactly those).
- Colors, type and spacing: `spec/design-tokens.json`, carried by `app/theme.toml`
  (`app/tests/design_tokens.rs` holds them together).
- Strings: `i18n/locales/` (compiled into the app).
- Logic with fixed inputs and outputs: `spec/vectors/`, run by `core/tests/vectors.rs`.

## Before pushing

`mise run check` (contracts, the core's and the app's tests, analytics parity),
`app/scripts/check` (also ferrotwin doctor and the generated code against `app/golden/`) and
`mise run lint` (actionlint). CI runs these and builds the app for Android and the iOS
simulator. A change to what the CLI generates (a screen, the theme, a ferrotwin bump) shows up in
`app/golden/`: read the diff, then `BLESS=1 app/scripts/golden` in the same commit.

## The app

`app/` is its own Cargo workspace (README.md, "The app"). Run the CLI through
`app/scripts/ferrotwin` (the CLI of the pinned ferrotwin commit), and don't edit what it generates
(`app/target/`). Its builds stay in `app/target`, not the shared CARGO_TARGET_DIR. The Maestro
flows run against it with `app/scripts/flows`; all 14 pass before a merge that touches a screen.

## The Rust core

- The core stays platform-free. What only a platform can do comes in through traits the app
  implements: `AlertScheduler` (`Notifier` in `app/src/lib.rs`, on ferrotwin-notifications'
  alarms), the analytics sink (`app/src/analytics.rs`, on ferrotwin-posthog) and the photo cleaner
  (`clean_photos`, the profile photo files).
- Screens call the core as a Rust crate. A rule, format or calculation the screens need goes in
  the core, with a vector or test there, not into a screen.
- Run cargo for the core from `core/` (the mise tasks do): `core/.cargo/config.toml` trims the
  bundled SQLite, and a test fails if it isn't applied. `app/.cargo/config.toml` carries the
  same list for the app's builds; change both together.
- The database file, path, schema and Room identity hash must not change without a migration
  (`core/src/store/migrations.rs`, `docs/release-versioning.md`). Installs from the RN, KMP and
  native apps are upgrade-tested (`maestro/upgrade/`; the native apps are built from d494e28 by
  `maestro/upgrade/native-app.sh`). So are notification channel ids (`app/docs/upgrade-android.md`).

## Load limits on the dev machine

This box has 48 GB. Unchecked parallel builds and emulators once exhausted it and it had to
be rebooted (2026-10-10). So:

- Cargo and Gradle builds go through `scripts/heavy.sh` (the mise tasks do): one at a time,
  only with 8 GB+ available, at low priority. The core's builds share one `CARGO_TARGET_DIR`
  across worktrees; the app's stay in each worktree's `app/target`.
- At most 2 emulators: `scripts/emulator.sh up <port>` / `down <port>` (it waits for a slot and
  for 12 GB+ available; each emulator takes 5 to 9 GB). The `nijii-watchdog` user service stops
  the newest emulator when memory runs low, and any emulator over 12 GB resident.
- `android:flows` / `android:fidelity` boot 4 emulators by default: run them with `DEVICES=1`.
  `app/scripts/flows` uses one (`PORT`, default 5580).
- Never `adb kill-server` or a global `./gradlew --stop`: they cut off other sessions' runs.
- At most 2 agents at once.
- iOS work runs on the Mac (`ssh "$NIJII_MAC"`, `mise run ios:remote <task>`). It's a
  laptop that may be asleep, so fail fast.

## Writing code here

This app is used in an emergency, so a failure path matters as much as the happy path. Each
rule below comes from a defect this codebase shipped or nearly shipped (review of 2026-10-11),
first in the native apps; they hold the same in the Rust screens.

- **Lifetimes.** Before you start work off the UI thread (`ferrotwin::task::spawn`, a thread),
  decide who owns it and who waits for it. A write the user is leaving after runs detached
  (`.detach()`, as Profile's save does) or completes before navigating; a task tied to a
  screen that's left is cut off halfway.
- **Errors aren't optional by default.**
  - Every store call returns a `Result`. Ignore one (`.ok()`, `let _ =`) only when failing
    really doesn't matter. Otherwise report `save_failed` (`analytics::save_failed`) and show
    it (`common:saveFailed`).
  - Keep "it failed" and "there's nothing there" apart. A failed read must never be treated
    as empty and then overwritten (an emergency was nearly restarted this way).
- **Critical before optional.** On a screen's load path, nothing optional (profile,
  places) sits before or blocks the critical read (the active emergency).
- **Shared core.** Every fallible core function returns a `Result` with the core's error type,
  never a panic: a panic in the app's library takes the whole app down on both platforms. A
  write of more than one statement goes in one transaction.
- **Effects.**
  - A screen's `on_enter`/`on_resume` handler or an `on_change` re-reads everything it uses
    rather than trusting a value it captured earlier.
  - An effect that persists state must not run again after that state was cleared. When an
    emergency ends, nothing saves it again.
  - Nothing that does disk work or decodes images runs on the UI thread: use
    `ferrotwin::task::spawn(ferrotwin::task::blocking(…), …)` and come back with the result.
- **Types, not strings, across a boundary.**
  - Build URIs and dial strings with the helpers that encode them (`dial_string` for phone
    numbers), never by concatenating strings.
  - Settings keys, outcomes, profile fields (`ProfileField`) and step ids are the core's
    constants or enums.
  - Parse a value once, where it comes in (`ActiveEmergency`'s start time); don't re-parse it
    at each use.
  - No `unwrap()` or `expect()` on anything that can fail at run time; tests may.
- **Parity on failure.** Android and iOS behave the same when something fails, not just when it
  works: the same error shown, the same event reported. The screens are shared, so this is
  about the platform crates (notifications, photos, links), which differ underneath.
- **Hostile conditions.** Consider what happens on reboot, process death, rotation, a
  font-size change (the Android activity is recreated) and a full disk. State that must
  survive goes in `#[saved]` or the store.
- **Deletion.** Anything the app creates (files, photos, notifications, analytics identity)
  is removed by Delete Account (`Store::clear_all_data` and the photo cleaner).
- **Tests prove the fix.** A fix comes with a test that fails without it, including the
  failure path. Make the store throw, drop the task, deny the permission. Prefer tests of the
  screen's model that drive the real action over golden diffs.
- **Strings and access.** Every user-facing string comes from `i18n/locales/` (`t!`), including
  "OK". Controls have an accessibility role, state and label.
- **Comments say the rule.** State why in a sentence. A finding id (F-n, P-n) or "Port of …"
  can follow it, but can't replace it.

## Keyboard avoidance

Every screen with a text field keeps its focused field and its bottom button above the
keyboard, on both platforms: Android's IME inset, and on iOS a form that dragging dismisses
(number and phone keypads have no Return key, so dragging the form is the way to close them).
Screens shipped without this twice in the past. Check a new or changed form on a device with
the keyboard up.

## Visual fidelity

`spec/goldens/` (light, dark, large text) and `maestro/fidelity.py` hold the screens to the
reference; `maestro/README.md` has the commands. A deliberate visual change re-blesses the
goldens and lowers or raises the marks in its own commit.
