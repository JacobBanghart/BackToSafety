# Architecture

Back to Safety is one app, written in Rust: its screens are [ferrotwin](https://github.com/JacobBanghart/ferrotwin)
`screen!`s on a Rust core, and the ferrotwin CLI generates the Jetpack Compose (Android) and SwiftUI
(iOS) projects the stores get.

| Part | Where | What |
| --- | --- | --- |
| Rust core | `core/` | Models, the SQLite store (rusqlite, the Room v2 schema), migrations, the emergency protocol, readout text, formatters, i18n, analytics events, EmergencyAway, AppClock. No UI and no platform code: what only a platform can do comes in through traits the app implements (`AlertScheduler`, the analytics sink, the photo cleaner). Why Rust: `docs/decisions/rust-core.md`. |
| App | `app/` | Every screen as a Rust `screen!` (`src/`), the app's settings (`ferrotwin.toml`: id, name, version, links, permissions), its theme (`theme.toml`), assets and tests. It uses the core as a Rust crate (`nijii-core`, a path dependency) and ferrotwin's crates for the platform: notifications and alarms, PostHog, photos, the contact picker, links, haptics. It's its own Cargo workspace (`app/Cargo.lock`, `app/target`). |
| Generated projects | `app/target/ferrotwin/nijii/{android,ios}` | What `app/scripts/ferrotwin generate` / `build` writes: a Gradle project and an XcodeGen project around the app's library, with each screen's Compose and SwiftUI. Never edited and never committed. `app/golden/` holds the generated screens the app is held to. |
| Contracts | `spec/` | What the app is held to: design tokens, analytics events, testIDs, the DB schema and seed rows, logic vectors, the feature inventory, screenshot goldens and fidelity marks, and the upgrade fixture. |
| Device harness | `maestro/` | Maestro flows, screen captures and comparisons, reorder gestures, and the upgrade tests. |
| Website | `site/` | The public site and privacy policy (GitHub Pages). |

The app replaced two hand-written native apps: a Compose app in `android/` and a SwiftUI app in
`ios/`, both on the same core through UniFFI. They were removed after d494e28, the last commit
that has them. The ferrotwin app kept their identifiers (`com.backtosafety.app`), notification
channel ids, database location and schema, and data, so it installs over them as an update
(`app/docs/upgrade-android.md`, `.github/workflows/upgrade-ios.yml`). `app/docs/parity-audit.md`
is how it was held to them.

Those native apps had replaced a React Native app (removed 2026-10-09).
`docs/history/PARITY_PLAN.md` records how parity with it was established, and
`docs/history/RUST_CORE_PORT_LOG.md` how the shared core moved from Kotlin Multiplatform to Rust.
Code comments that cite a native file (`CountdownService.kt`, `App.kt`) or an RN file ("Port of
app/contacts.tsx") point into that history: d494e28 for the native apps, the RN removal commit
for RN.

The core still exports its UniFFI surface (`core/src/ffi.rs`, `core/uniffi-bindgen`), which the
native apps used. Its tests (`core/tests/ffi.rs`) keep it working. The app calls the core in Rust
and doesn't go through it.

## Shared resources

- `i18n/locales/<lang>/<namespace>.json`: every string. The app compiles them in
  (`ferrotwin.toml` `[i18n]`; `Translations` in the core implements the i18next subset the strings
  use).
- `app/assets/`: the app's icon and images (`ferrotwin.toml` names them).
- `version.json`: the version and the build numbers each store has had; the release workflows
  stamp the tag's version and the build into it and into `app/ferrotwin.toml` (`scripts/stamp-version`).

## Generated code

- `spec/analytics-events.json` → `AnalyticsEvent` (`core/build.rs`).
- `spec/design-tokens.json` isn't generated into the app: `app/theme.toml` carries the values,
  and `app/tests/design_tokens.rs` holds it to the tokens in light and dark mode.
- The Compose and SwiftUI of every screen, and the theme's `Tokens`: the ferrotwin CLI, from
  `app/src` and `app/theme.toml`, held to `app/golden/` (`app/scripts/golden`).

## Checks

Fast, no device. CI runs all of them (`ci.yml`, `app.yml`). Cargo and Gradle builds run through
`scripts/heavy.sh`, which queues them (`CLAUDE.md`, "Load limits on the dev machine"):

- `spec/check.py`: every testID in the app's screens, feature coverage, locale parity, option
  lists vs the schema.
- `cargo test -p nijii-core` (`core/tests`): spec/vectors, the store and migrations (against
  the committed upgrade fixture and `spec/room-schema-v2.json`), EmergencyAway, the FFI surface.
- The app's tests (`cargo test` in `app/`): the screens' models, including failure paths;
  analytics parity (`app/tests/analytics_parity.rs`: the app and the core send exactly the
  events in `spec/analytics-events.json`); the theme against the design tokens.
- `mise run check` runs those three. `app/scripts/check` runs the app's tests, `ferrotwin doctor`
  and the goldens; `BUILD=1` adds the Android build. CI also builds the app for the iOS
  simulator.
- `mise run lint`: actionlint, which runs shellcheck on the workflows' scripts.

On devices (a Linux machine with KVM for Android, the Mac for iOS; `maestro/README.md`):

- `app/scripts/flows`: the 14 Maestro flows, each on a fresh emulator.
- `mise run android:flows` / `ios:flows`: every flow and the reorder gestures, on several devices.
- `mise run android:fidelity` / `ios:fidelity`: every screen against the goldens.
- `maestro/upgrade/`: the store update from the native apps (built from d494e28) and the
  data upgrade from the RN fixture.
- From another machine, `mise run ios:remote <task>` runs a task on the Mac.

## Releases

Pushing a `v*` tag runs `android-release.yml` (the signed AAB, attached to the GitHub release) and
`ios-release.yml` (the archive, on GitHub's hosted macOS runner, uploaded to App Store Connect).
Both build the app with the ferrotwin CLI. See `docs/release-step-by-step.md`.
