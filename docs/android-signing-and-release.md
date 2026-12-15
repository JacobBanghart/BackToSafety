# Android Signing and Release

This project can produce Play Store-ready Android bundles using GitHub Actions + your own keystore.

## 1) Generate a release keystore (one time)

Run locally:

```bash
keytool -genkeypair -v \
  -keystore release.keystore \
  -alias release \
  -keyalg RSA \
  -keysize 2048 \
  -validity 10000
```

Save the four values somewhere safe:

- Keystore file (`release.keystore`)
- Keystore password
- Key alias (example: `release`)
- Key password

Never commit this file.

## 2) Add GitHub repository secrets

Convert keystore to base64:

```bash
base64 -w 0 release.keystore
```

In GitHub repo settings, add these secrets:

- `ANDROID_KEYSTORE_BASE64` - base64 string output
- `ANDROID_KEYSTORE_PASSWORD` - keystore password
- `ANDROID_KEY_ALIAS` - key alias
- `ANDROID_KEY_PASSWORD` - key password

## 3) Run release workflow

Workflow file: `.github/workflows/android-release.yml`

Trigger options:

- Manual (recommended): Actions -> `Android Release Build` -> Run workflow
- Tag push (optional): `git tag v1.0.1 && git push origin v1.0.1`

GitHub Release integration:

- Publishing a GitHub Release triggers this workflow and attaches `app-release.aab` to the release assets.
- Tag pushes and manual runs still upload the AAB as a workflow artifact.
- Release attachment uses a GitHub Action (`softprops/action-gh-release`) so no runner-local `gh` CLI install is required.

No GitHub Release object is required. Running the workflow manually is enough.

Output artifact:

- Artifact name includes version context (tag or run number), for example:
  - `app-release-aab-v1.0.2`
- AAB filename is versioned, for example:
  - `BackToSafety-v1.0.2.aab`

Android app version metadata in CI (`scripts/stamp-version`, which writes `version.json` and
`app/ferrotwin.toml` before the build):

- `versionName` is a `v*` tag's version without the `v` (`v1.4.0` → `1.4.0`); a manual run or
  an `internal-…` tag keeps `version.json`'s.
- `versionCode` is the workflow's run number, or `X` for an `internal-v1.0.0-buildX` tag. It must
  be above `android.lastStoreBuild` in `version.json` (the highest the Play Store has had, from
  the RN, native and ferrotwin builds alike); the stamp refuses it otherwise.

## 4) Upload to Google Play

Use Play Console:

1. Open your app -> Testing -> Internal testing
2. Create release
3. Upload `app-release.aab`
4. Add release notes
5. Roll out to internal testers

## 5) First-time Play Console flow (recommended)

Use this order for your first Android app submission:

1. Complete required Play declarations/forms first (or as prompted):
   - Data safety
   - Ads declaration
   - Content rating
   - Target audience
   - App access
2. Accept the policy declaration once the answers are accurate.
3. Run GitHub Action `Android Release Build`.
4. Download artifact `app-release-aab` from the workflow run.
5. Create an Internal testing release in Play Console and upload the AAB.
6. Add release notes and roll out to internal testers.
7. Install from internal track on a real device and verify critical flows.

Suggested smoke test list:

- App opens and onboarding works
- Contact import works (the system picker, no contacts permission)
- Camera/photo permission flows work
- Emergency SMS handoff works
- No unexpected permission prompts on startup

## Notes

- The app is `app/` (Rust screens on ferrotwin). `app/scripts/ferrotwin build android --release` builds
  the APK and the AAB, in `app/target/ferrotwin/nijii/android/app/build/outputs/`. The workflow
  builds every ABI the Play Store build has shipped: `--abis arm64-v8a,armeabi-v7a,x86_64,x86`.
- It signs with the upload key from these env vars when they're set; the workflow sets them from
  the same secrets the native and RN releases used, so Play App Signing sees the same upload key
  and users update in place:
  - `FERROTWIN_KEYSTORE` (the decoded `ANDROID_KEYSTORE_BASE64`)
  - `FERROTWIN_KEYSTORE_PASSWORD` (`ANDROID_KEYSTORE_PASSWORD`)
  - `FERROTWIN_KEY_ALIAS` (`ANDROID_KEY_ALIAS`)
  - `FERROTWIN_KEY_PASSWORD` (`ANDROID_KEY_PASSWORD`)
- Without them (local and harness builds), release builds sign with the debug key so they
  install on a device or emulator; the CLI says so. Never upload one of those.
- `POSTHOG_KEY` and `POSTHOG_HOST` are compiled in at build time (`app/src/analytics.rs`); the
  workflow sets them. Without them the app sends nothing.
- CI installs the Android SDK packages it needs (the NDK, `platforms;android-37.0`,
  `build-tools;36.0.0`) into mise's Android SDK.
