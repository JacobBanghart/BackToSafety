# Back to Safety

An app for caregivers of people with dementia or other wandering risks: a guided 15-minute
search when someone goes missing, a one-tap info sheet for 911, and the profile, emergency
contacts and familiar places it draws on. Everything is stored on the device.

Native on both platforms: Jetpack Compose on Android and SwiftUI on iOS, on a shared Kotlin
Multiplatform core. See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

- Privacy policy: https://backtosafety.app/privacy
- Android package and iOS bundle ID: `com.backtosafety.app`

## Features

- Emergency protocol: an 11-step checklist with a 15-minute countdown, haptic alerts, one-tap
  911 calling, and an SMS to the alert circle
- Info sheet: the 911 call script and full details, ready to read or copy
- Profile: photo, appearance, medical, communication and device details
- Emergency contacts: import from the address book or add by hand, drag to reorder
- Familiar places: where to look first, with risk levels, drag to reorder
- Light and dark themes; text that scales with Dynamic Type and font size

## Setup

Tools are pinned in `mise.toml` and installed by [mise](https://mise.jdx.dev): Java 17, the
Android SDK, Maestro, ktlint, SwiftFormat and gitleaks.

```sh
curl https://mise.run | sh          # or: brew install mise (see mise.jdx.dev for shell activation)
mise trust && mise install          # the pinned tools
git config core.hooksPath .githooks # pre-commit secret scan, pre-push contract check
mise tasks                          # every task below, with descriptions
```

Not installed by mise:

| Needed for | What |
| --- | --- |
| Contract checks, screenshot comparison (`spec/check.py`, `maestro/*.py`) | Python 3 (the fidelity tasks install Pillow into `.venv` themselves) |
| `ios:runner`, `ios:snapshots` | The [GitHub CLI](https://cli.github.com) (`gh`), signed in |
| Android emulators on Linux | KVM (`/dev/kvm` writable, or the `kvm` group) |
| Anything iOS (on the Mac) | Xcode with an iOS simulator runtime, and XcodeGen (`brew install xcodegen`); `mise run ios:setup` checks both |
| `ios:remote` from another machine | SSH access to the Mac; `NIJII_MAC` (default `the Mac`) and `NIJII_MAC_DIR` (default `nijii-remote`) say where |

## Tasks

Fast, no device (CI runs these on every push):

| Task | What it does |
| --- | --- |
| `mise run check` | Spec contracts (`spec/check.py`), the Rust core's tests and analytics parity |
| `mise run lint` | ktlint and SwiftFormat; `FIX=1` fixes what they can |
| `mise run snapshots` | Android screen snapshots against `src/test/snapshots`; `RECORD=1` re-records |
| `mise run ios:snapshots` | Copies the iOS snapshots CI recorded for this commit into the repo (iOS snapshots run on CI's Mac) |

Run the apps:

| Task | What it does |
| --- | --- |
| `mise run android` | Build and run the Android app on a connected phone, or an emulator it starts (`android:run`) |
| `mise run android:emulator` | Start an emulator with a window (creates it the first time) |
| `mise run android:sdk` | Install the SDK packages the build needs (the other Android tasks do this first) |
| `mise run ios` | Build and run the iOS app on a simulator (`ios:run`; on the Mac) |
| `mise run ios:sim [N]` | Boot N simulators with the harness's fixed status bar and contact |
| `mise run ios:setup` | Check the Mac has Xcode, XcodeGen and a simulator runtime |

To work in Xcode instead: `cd ios && xcodegen generate && open BackToSafety.xcodeproj`.
Its first build phase rebuilds the Rust core (`ios:core`), so Run always picks up Rust changes.

On devices (build the app, start fresh devices, run, shut down; `DEVICES=n` sets how many):

| Task | What it does |
| --- | --- |
| `mise run android:flows` / `ios:flows` | Every Maestro flow and the drag-to-reorder gestures |
| `mise run android:fidelity` / `ios:fidelity` | Every screen in light, dark and large text against the goldens |

The Mac:

| Task | What it does |
| --- | --- |
| `mise run ios:remote <task>` | From another machine: copy this working copy to the Mac and run a task there (says so quickly when the Mac is asleep) |
| `mise run ios:runner` | Check the Mac's GitHub Actions runner (iOS releases) and start it if the Mac is up |

## Repository

```
core/          Rust core (UniFFI): store, migrations, protocol, readout, i18n, analytics
android/       Android app (Jetpack Compose; Gradle project, module app/)
ios/           iOS app (SwiftUI; project.yml -> Xcode project)
twinui/        The same app on twinui: every screen in Rust (`screen!`), Compose and SwiftUI generated
spec/          Contracts both apps meet: tokens, events, testIDs, schema, vectors, goldens
maestro/       Device flows, screenshot fidelity, upgrade and gesture tests
i18n/locales/  Strings for both apps
assets/        Shared images
mise-tasks/    Every dev command (`mise tasks`)
scripts/       Dev-box tooling: build queue, emulators, measurements, secret scan
site/          Public website and privacy policy (GitHub Pages)
docs/          Architecture, decisions, release, signing, store and product docs
```

## The twinui app

`twinui/` is Back to Safety on [twinui](https://github.com/JacobBanghart/twinui) (private): the
same core, catalog and app id, with every screen written once in Rust as a `screen!` and its
Compose and SwiftUI generated by the twinui CLI. It holds only Rust and data: `src/` (the
screens), `twinui.toml` (app id, name, version, links), `theme.toml`, `assets/`, `tests/`,
`golden/` (the generated code it's held to), `ui-states/` and `datasets/` (for visual
comparisons), and `scripts/`. It's its own Cargo workspace with its own `Cargo.lock` and
`twinui/target/`, and uses `core/` (`nijii-core`, a path dependency), `i18n/locales/` (compiled
in), `spec/` (analytics parity) and `maestro/flows/`.

twinui comes from git, pinned to one commit in `twinui/Cargo.toml`. The repository is private,
so cargo fetches it with the git CLI (`twinui/.cargo/config.toml`): your git needs read access to
it. The CLI must be the same commit as the crates (it refuses another), so run it through
`twinui/scripts/twinui`, which installs that commit's CLI into `~/.cache/twinui-cli/` on first use.

```sh
cd twinui
cargo test                                     # the screens' models, analytics parity
scripts/check                                  # …and doctor, and the generated code against golden/
BUILD=1 scripts/check                          # …and the Android build for the emulator
scripts/twinui build android --abis x86_64     # the debug APK: target/twinui/nijii/android/app/build/outputs/apk/debug/
scripts/twinui run android --abis x86_64 --serial emulator-5580
scripts/twinui generate ios                    # the Xcode project in target/twinui/nijii/ios (twinui build ios on a Mac)
PORT=5580 scripts/flows                        # the 14 Maestro flows in maestro/flows, each on a fresh emulator
scripts/flows settings readout                 # …or some of them; results in target/flows/results.md
```

The generated projects are in `twinui/target/twinui/nijii/{android,ios}`; don't edit them.
Release builds: `scripts/twinui build android --release` (signed with `TWINUI_KEYSTORE`,
`TWINUI_KEYSTORE_PASSWORD`, `TWINUI_KEY_ALIAS`, `TWINUI_KEY_PASSWORD`; the debug key without).
CI (`.github/workflows/twinui.yml`) runs `BUILD=1 scripts/check` on the dev machine's self-hosted
runner; the flows stay on the dev machine.

### Bumping twinui

1. Read what changed in twinui between the two commits (its CHANGELOG.md, **Breaking** first).
2. Put the new commit (or, once twinui tags releases, `tag = "v…"` instead of `rev`) on every
   twinui crate in `twinui/Cargo.toml`, the same on all of them; doctor fails when they come
   from more than one. Then `cargo fetch` in `twinui/` updates `Cargo.lock` (scripts/check
   builds `--locked`, so it won't).
3. `scripts/check`. scripts/twinui installs the new commit's CLI by itself. It compares
   `Cargo.lock` with twinui's own: UniFFI must be the same version (`cargo update -p uniffi
   --precise <twinui's>`), and it lists any other crate both lock at different versions.
4. A difference in `golden/` is what the new emitters write for this app: read it, then
   `BLESS=1 scripts/golden` and commit the goldens with the bump, saying why they changed.
5. `BUILD=1 scripts/check`, then `scripts/flows` on an emulator (all 14 pass), and the iOS build on
   the Mac when the change touches the Swift side.

See [twinui/docs/exact-alarms.md](twinui/docs/exact-alarms.md) for how to check the exact-alarm prompt on a release build (the flows run debug builds, which skip it).

## Releases

Push a `v*` tag: CI builds and signs both apps, uploads iOS to App Store Connect and attaches
the Android bundle to the GitHub release. See
[docs/release-step-by-step.md](docs/release-step-by-step.md).
