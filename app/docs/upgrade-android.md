# The Android store update: hand-written app → ferrotwin app

When the store builds switch from the hand-written Android app to the ferrotwin app (`app/`), Play installs the ferrotwin APK over the native one: same package
(`com.backtosafety.app`), same signing key, higher versionCode. Nothing runs in between, so
whatever the native app left on the phone (database, photo files, notification channels,
permissions, alarms, shared preferences) is what the ferrotwin app starts from. This page is what was
checked, how, and what's still open. Tested 2026-12-07 on an API 36 emulator (Google APIs, x86_64).

## Rerunning it

From the repository root, on one emulator (`scripts/emulator.sh up 5580`,
`ANDROID_SERIAL=emulator-5580`):

```sh
# The native app as shipped (release, R8 on), signed with the debug key. It left the repository
# after d494e28; native-app.sh builds that commit's android/ in a temporary git worktree.
maestro/upgrade/native-app.sh android /tmp/native.apk

# The ferrotwin app, release, signed with the debug key (FERROTWIN_KEYSTORE unset; the CLI says so).
# Its versionCode is ferrotwin.toml's `build`; there's no CLI flag, so raise it for the test and put
# it back (the store build must also be higher than the native app's last versionCode).
cd app && sed -i 's/^build = .*/build = 1000/' ferrotwin.toml
../scripts/heavy.sh scripts/ferrotwin build android --release --abis x86_64
git checkout ferrotwin.toml && cd ..
cp app/target/ferrotwin/nijii/android/app/build/outputs/apk/release/app-release.apk /tmp/ferrotwin.apk

maestro/upgrade/ferrotwin-upgrade.sh /tmp/native.apk /tmp/ferrotwin.apk /tmp/ferrotwin-upgrade
```

To check the PostHog identity too, build both with a PostHog key that sends nowhere:
`POSTHOG_KEY=phc_upgrade_test POSTHOG_HOST=http://127.0.0.1:9` in the environment of both builds
(each reads them at build time). Without a key neither app sets up PostHog, and the script notes
that it couldn't compare.

`WAIT_ALERT=0` skips the ten-minute wait for the countdown's warning; `WAIT_STALE=1` also waits for
the native app's leftover alarms to go off. Release builds have no clock test seam in either app,
so the alert test runs on real time.

The script (`maestro/upgrade/ferrotwin-upgrade.sh`):

1. Installs the native build, grants notifications (as the user answering Home's prompt), and
   fills data through the UI: `fill.yaml` (onboarding, profile, a contact, a place, dark theme,
   an emergency with two steps checked and clothing noted) and `fill-more.yaml` (leaves the
   emergency's screen, which arms its alerts; a profile photo from the photo picker, two more
   contacts, a second place). Then it presses Home. Nothing force-stops the app after the
   emergency starts, because a force-stop cancels its alarms.
2. Snapshots `before/`: `dumpsys package` (granted and requested permissions, flags), `appops`,
   `sqlite3 .dump` of the database, the settings rows, `files/` and `shared_prefs/` (with
   contents), photo hashes, the package's notification channels and posted notifications
   (`dumpsys notification`), its alarms (`dumpsys alarm`, with the component each one targets),
   its services, and a screenshot.
3. `adb install -r` the ferrotwin build without opening it, waits 15 s (MY_PACKAGE_REPLACED), and
   snapshots `after-update/`.
4. Opens it from the launcher (`monkey`, which doesn't force-stop the app or touch permissions;
   Maestro's `launchApp` grants every permission, and `permissions: unset` revokes them, which
   kills the process). `verify-more.yaml` checks Home, the photo, the three contacts and the two
   places. It takes a screenshot of Home, then snapshots `after-launch/`.
5. Checks everything below and waits for the warning alert. Then it runs `verify.yaml`, the
   upgrade.sh checks, which force-stops the app.

It runs every check, prints `ok:`, `FAIL:` or `note:` for each, and exits non-zero if one
failed. `upgrade.sh`'s modes (`install-over`, `capture`, `restore`) are unchanged.

## Results

Native build: versionCode 13, minSdk 24, R8 on. ferrotwin build (ferrotwin v0.2.0): versionCode 1000,
minSdk 26. Both are signed with the same debug certificate (SHA-256 `977586fa…4141b`). Run 1 is
the ferrotwin app as it was on main (9a1584d), and run 3 is with this branch's fix. Run 2 is left
out: it showed the `permissions: unset` problem in step 4.

| What | Before (native) | After update + first launch (ferrotwin) | |
|---|---|---|---|
| Database rows (contacts 3, destinations 2, incidents 1, onboarding 6, profile 1, safety_checks 12, settings 5, Room identity) | 35 `INSERT`s | identical dump | kept |
| Settings: `device_id`, `theme_preference=dark`, `notifications_prompted=1`, `active_emergency` (started at, "Blue jacket", 2 steps, incident 1) | | the same, and no setting added | kept |
| Onboarding | done | opens at Home, not Welcome | kept |
| Profile photo `files/profile_photo_<ms>.jpg` (URI in the DB) | sha256 `294561…8969` | same file, shown on Home and Profile | kept |
| Theme | dark | Home renders dark (mean luminance 25/255) | kept |
| Active emergency | running, alerts armed | Home shows "Emergency In Progress · 12:26 remaining · 2/11 steps"; `verify.yaml` sees the steps and clothing | kept |
| PostHog identity (`shared_prefs/posthog-android-<key>.xml`; both apps use posthog-android 3.72.1) | distinctId = device_id, anonymousId `01a2…` | the same file, the same values | kept |
| Runtime permissions | POST_NOTIFICATIONS granted | POST_NOTIFICATIONS granted | kept |
| Notification channels | `emergency_ongoing` ("Emergency in progress", importance LOW) | run 1: **`emergency-search` ("Emergency Search") added, `emergency_ongoing` orphaned**; run 3: `emergency_ongoing` with the same importance and fields, plus `emergency_countdown_warning`/`_expired`, which the native app creates on its first alert | fixed |
| Ongoing countdown notification | native service, id 99 | gone with the native process; the ferrotwin `OngoingService` is running and posting by MY_PACKAGE_REPLACED, **before the app is opened** | kept |
| Countdown alarms | 2 × `.emergency.CountdownAlertReceiver` (inexact) | the ferrotwin app re-arms both (`dev.ferrotwin.notifications.AlarmReceiver`, the same due times) on MY_PACKAGE_REPLACED, before it's opened; the 2 native alarms stay set, then go off with nothing receiving them: no crash, nothing posted (run 3, `WAIT_STALE=1`) | kept |
| Alerts after the update | | warning: run 1 due 09:01:32, posted 09:01:33; run 3 due 09:20:10, posted 09:20:17 (`emergency_countdown_warning`). Run 3's expired alert: due 09:25:10, posted 09:25:10.05 (`emergency_countdown_expired`), with the ongoing notification turning to its ended text at the same moment | fire |
| Auto Backup | `allowBackup=true`, shared prefs only (`backup_rules.xml`) | `allowBackup=false` and no device transfer (ferrotwin's default) | changed: see below |
| Requested permissions | — | adds READ_CONTACTS, WRITE_CONTACTS (ferrotwin-contacts) and SCHEDULE_EXACT_ALARM (ferrotwin-notifications); none granted by the update | new |

Why the update re-arms everything without being opened: Android starts the app for
`MY_PACKAGE_REPLACED` (ferrotwin-notifications' `BootReceiver` listens for it), which runs
`Application.onCreate`, and so the app's `start()`. With a search in the store, `start()` calls
`emergency::resume`: `EmergencyAway.left` schedules the alerts that are still to come, and
`show_countdown` starts the ongoing service. That's allowed from MY_PACKAGE_REPLACED, which is
exempt from Android's limits on starting a foreground service from the background. ferrotwin's own
stored alerts (`shared_prefs/twinui.notifications.*`, named before the rename) are empty on the
first update, so it's the app's `resume` that matters, not ferrotwin's `rearm`.

## Fixed here

- **The ongoing notification's channel.** It was `emergency-search`, named from `emergency:screenTitle`.
  On an updated phone it was a second channel in Settings ("Emergency Search"), next to the native
  app's `emergency_ongoing` ("Emergency in progress"). The old channel stayed there, orphaned, with
  whatever the user had set on it. It's now `emergency_ongoing`, named from
  `emergency:ongoing.channel` like the native app's (`src/emergency.rs`, `src/lib.rs`).
  `channels_keep_the_hand_written_apps_ids` in `src/lib.rs` pins all three ids. It also checks them
  against the Kotlin while `android/` is in the repository, and it fails without the fix.

## Open: decisions and ferrotwin (framework) items

None of these loses user data in the update. Each one is something to decide, or a generic ferrotwin
change, described here without app-specific code.

1. **versionCode (release blocker).** The native release workflow stamps the run number into
   `version.json`, and the native store builds are around 63 and up. The ferrotwin app's versionCode
   is ferrotwin.toml's static `build = 13`, so built as it is, Play rejects it (or `adb` sees a
   downgrade). The ferrotwin release has to stamp a `build` above the last native versionCode.
   *ferrotwin:* a build-number override for `ferrotwin build android|ios` (a `--build <n>` flag or a
   `FERROTWIN_BUILD` environment variable) would let a workflow stamp it without editing
   ferrotwin.toml, as the native workflow does with version.json.
2. **ABIs and minSdk (who gets the update).** The native app ships arm64-v8a, armeabi-v7a, x86 and
   x86_64 with minSdk 24. `ferrotwin build android` builds arm64-v8a and x86_64 by default, with
   minSdk 26. Phones on 32-bit ARM or x86, or on Android 7.x, would stay on the last native
   version and get no more updates. Decide: either build the release with
   `--abis arm64-v8a,armeabi-v7a,x86_64,x86`, or accept the cut. ferrotwin.toml has `min-sdk`, but
   whether ferrotwin's generated app works below 26 wasn't tested: its icon and assets assume 26.
   *ferrotwin:* say which ABIs and the lowest minSdk the runtime supports.
3. **Leftover native alarms.** The native app's two backstop alarms (PendingIntents to
   `com.backtosafety.app/.emergency.CountdownAlertReceiver`, request codes 0 and 1, one-shot,
   immutable) stay registered after the update. They target a class the ferrotwin APK doesn't
   have, so when they go off the broadcast has no receiver. In run 3 both went off during the
   wait, with no crash and nothing posted. The only cost is a wake-up. *ferrotwin (optional):* a way to cancel alarms an earlier
   version of the app set, by component and request code, at start or on
   MY_PACKAGE_REPLACED. For example, a ferrotwin.toml list of legacy broadcast receivers that
   ferrotwin-notifications cancels with `FLAG_NO_CREATE` lookups. The class doesn't need to exist
   to cancel it.
4. **Auto Backup.** The native app backed up shared preferences only (not the database:
   "Your information never leaves this device"), and the only shared preferences are PostHog's
   identity. ferrotwin's default turns backup off, and `backup = true` turns on full Auto Backup,
   database included, which would break that promise. Nothing a user sees is lost: a restored
   phone never had the database. Decide: accept `allowBackup=false` (recommended). Otherwise
   *ferrotwin:* backup rules per domain (include or exclude, for cloud and device transfer), not
   all or nothing.
5. **New permissions.** The ferrotwin app asks for READ_CONTACTS and WRITE_CONTACTS (ferrotwin-contacts),
   where the native app imports through the system's contact picker with no permission. The
   update grants neither, so the user is asked when importing. Play's Data safety form and
   permission declarations may need updating. *ferrotwin:* an import through `ACTION_PICK` on
   `ContactsContract.CommonDataKinds.Phone` (a one-time grant of the picked row, as the native app
   does), with READ/WRITE_CONTACTS only for capabilities that need them. SCHEDULE_EXACT_ALARM is
   new as well. It's off by default on Android 14 and later, so it stays off after the update,
   and the ferrotwin app asks for it on Home (`exact-alarms.md`). The native app never had exact
   alarms, so nothing regresses.
6. **Language (latent).** The native app keeps the user's language in the `language_preference`
   setting. The ferrotwin app uses the OS's per-app language and doesn't read that row. Release
   builds ship only English today (Spanish waits for review), so nothing changes now. When
   Spanish ships, `start()` should apply `language_preference` once if no per-app language is
   set. That fix is app-only.
7. **The ongoing notification's text.** The native app says `emergency:ongoing.title` /
   `ongoing.body` (and `expiredTitle` / `expiredBody` once time's up). The ferrotwin app says
   `emergency:screenTitle` / `timer.hintActive` and the alert texts. That's a parity difference,
   not an upgrade one, so it's for the parity audit. (`src/emergency.rs` used to say the
   hand-written app has no ongoing notification; it has one, `CountdownService`, and the comment
   is corrected here.)

## Not covered

- A user's own changes to a channel (importance, sound, vibration). The script compares each
  channel's importance, vibration and `mUserLockedFields` before and after, and they're kept
  because the id is the same. It doesn't change them through Settings first.
- iOS (`maestro/upgrade/upgrade-ios.sh` covers data; notifications on iOS are per app, not per
  channel).
- A real Play update. `adb install -r` is the same package-replace path, but Play may also
  restore an App Bundle split differently.
