# twinui app parity audit (2026-12-07)

> The native apps (`android/`, `ios/`) were removed from the repository when this app became the
> one app (the "Retire the native apps" pull request; `twinui/` became `app/`). d494e28 is the last
> commit that has them. The `A/` and `I/` paths below are theirs, at 9a1584d (see **Paths**),
> which has them too. `T/` paths are now under `app/`.

What the twinui app (`app/`) lacks before it can replace the hand-written apps (`android/`,
`ios/`) in the stores. Read-only audit at origin/main 9a1584d; twinui pinned at v0.2.0. Rows marked
**FIXED** or **PARTIAL** say which commit closed them; the rest are open.

**Method.** Every user-visible behaviour of the native apps (Android primary, iOS second reference)
was compared with `app/src`, `twinui.toml`, `theme.toml` and `assets/`, and with what the
pinned twinui crates generate or do at runtime. Coverage: the 57 non-merge commits the native apps
got after the twinui app split off (`git log --no-merges 6a8ef35..2e2a6e6`, last section), every
screen, `spec/` (test IDs, analytics events, design tokens, storage), i18n keys,
notifications/alarms, accessibility, the manifest and Info.plist, and hostile conditions. Native
error paths were read rather than assumed. Several claims in the brief turned out to be wrong; see
P-1 and "Verified OK".

**Paths.** `A/` = `android/app/src/main/kotlin/com/backtosafety/app/`, `I/` = `ios/BackToSafety/`,
`T/` = `app/src/`, `tw:` = the twinui repository at v0.2.0 (`crates/…`). Line numbers are at
9a1584d.

**Classes.** **APP**: fixable in `app/src` (or `twinui.toml`/`theme.toml`/`assets`) with
existing building blocks. **FRAMEWORK**: needs a general capability in twinui. **CORE**: needs a
`core/` change. **UPGRADE**: affects data or state carried over from the installed native app
(flagged ⚠ in the tables). **INTENTIONAL**: a documented difference. **N/A**: not a parity item.
Sizes: S ≤ half a day, M about a day, L several days.

## Summary

50 gaps. By primary class:

| Class | Count | IDs |
| --- | --- | --- |
| APP | 32 | P-2, 4, 6–12, 16–22, 24, 25, 27, 29, 31, 33–35, 37–39, 42–46 |
| FRAMEWORK | 15 | P-3, 5, 13, 14, 23, 26, 28, 30, 32, 36, 40, 41, 47, 48, 49 |
| CORE | 1 | P-1 |
| INTENTIONAL | 1 | P-15 |
| N/A (release prerequisite) | 1 | P-50 |

Some items are mostly one class but need a small piece of another (for example P-8: the warning
is APP, its "Open Settings" button FRAMEWORK). Each row names both.

**UPGRADE items (6):** P-12, P-13, P-26, P-36, P-47, P-50. Full text under "UPGRADE items" below.

**Fix first: emergency safety and data loss.**

- P-6: a failed read of the running emergency starts a new one over it.
- P-22: a failed profile read gives an empty form, and Save overwrites the stored profile.
- P-7: "911 called" is recorded and the step ticked even when no dialer opened.
- P-9: after a crash or restart with the screen showing, the "call 911" catch-up is lost.
- P-1: the app crashes at launch when the database can't open.
- P-4: session replay is on, against the privacy policy.
- P-2: replaced photos and Delete Account leave the person's photos on disk.
- P-13: an alert the native app scheduled can fire after the person was found in the twinui app.

The largest single item is the visual one, P-43. Both native apps were redesigned after the split
(PR #10 "hill-climb-95", 0a4e791, about 3,000 changed lines) and `spec/design-tokens.json` changed
for contrast (P-44). The twinui app shows the pre-redesign layout on every screen.

### Proposed fix lanes (split by file ownership)

The three app lanes edit separate files, so they can run in parallel. Lane 3 lands `theme.toml`
(P-44) first, because the other lanes' visual work builds on its tokens. The framework lane runs in
the twinui repository. The app lanes take its building blocks after a twinui bump and work around
them until then.

| Lane | Owns | Items |
| --- | --- | --- |
| 1. Emergency, notifications, startup | `T/emergency.rs`, `T/lib.rs`, `T/analytics.rs`, `twinui.toml` (except `[app]` icon/version), `core/` for P-1 | P-1, 2, 3 (app side), 4, 6, 7, 8, 9, 10, 11, 12, 13 (app side), 39; emergency part of P-43 |
| 2. Onboarding, profile, contacts | `T/onboarding.rs`, `T/profile.rs`, `T/contacts.rs`, `T/components.rs` | P-18, 19, 20, 21, 22, 24, 25, 27, 28 (labels); P-5 app side (`restore_navigation`, coordinated with lane 1 on `twinui.toml`); visual P-43/45 for these screens |
| 3. Home, settings, readout, places, theme | `T/home.rs`, `T/settings.rs`, `T/readout.rs`, `T/destinations.rs`, `theme.toml`, `assets/`, `twinui.toml [app]` icon/version | P-16, 17, 29, 31, 33, 34, 35, 36 (app side), 37, 38, 42, 44 (first), 46; visual P-43/45 for these screens |
| F. twinui framework | twinui repository | P-3, 5, 7 (dial pauses, item 16), 8 (settings link), 13, 14, 23, 26, 28 (custom actions), 30, 32, 36, 40, 41, 47, 48, 49 |

P-50 (release workflow and signing) is CI work outside these lanes.

### FRAMEWORK items (generic capabilities twinui needs)

1. **PostHog flush and reset** (P-3): `twinui_posthog::flush()` and `reset()`, so an app can send
   a crash-critical event at once and forget the identity on account deletion.
2. **State across process death** (P-5): a screen model's fields (or chosen ones) saved and
   restored when the OS ends the app in the background, as `restore_navigation` already does for
   the stack. Also delivery of a photo-picker or cropper result that arrives in a new process.
3. **Open the app's notification settings** (P-8): `twinui_notifications::open_settings()`
   (Android `ACTION_APP_NOTIFICATION_SETTINGS`, iOS `openNotificationSettingsURLString`).
4. **Clearing notifications the app didn't schedule through twinui** (P-13): cancel pending and
   delivered notifications by platform identifier (iOS request identifiers, Android notification
   ids), and delete a notification channel. Needed after replacing an app that scheduled its own.
5. **App-supplied notification icon** (P-14): the small status-bar icon from the app's assets
   instead of `twin_notification`.
6. **Photo size cap and off-main-thread copy** (P-23, P-20): a maximum output size for the cropped
   photo (Android `outputRequestWidth/Height` with `RESIZE_INSIDE`, iOS downscale before
   `jpegData`), and the copy of the cropped file done off the UI thread.
7. **Permissionless contact picking on Android** (P-26): pick a single phone number through the
   system picker (`ACTION_PICK` on `Phone.CONTENT_URI`, a one-time grant) with no READ/WRITE_CONTACTS
   in the merged manifest. Return the chosen number, not the contact's first.
8. **Accessibility custom actions** (P-28): named actions on an element (e.g. "Move up"/"Move down"
   on a reorderable row), Compose `CustomAccessibilityAction` and SwiftUI `accessibilityAction`.
9. **Bottom sheet** (P-30): a modal anchored to the bottom edge, with drag-to-dismiss.
10. **Styled runs in text** (P-32): a `Text` made of spans, each with its own color, background or
    weight.
11. **Version and build from outside `twinui.toml`** (P-36): the CLI takes the marketing version
    and build number from the environment or a file at build time, so a release workflow can stamp
    them.
12. **Heading trait** (P-40): mark a `Text` as a heading for TalkBack/VoiceOver navigation.
13. **Checkable rows** (P-41): a tappable row with a checked state, the Checkbox role, and an
    app-worded state description ("Done"/"Not done").
14. **minSdk below 26** (P-47): either support `min_sdk = 24` (the icon and splash pipeline assumes
    26) or document 26 as the floor. The owner decides whether Android 7 users are dropped.
15. **Orientation, device family and Info.plist/privacy manifest** (P-48, P-49): lock to portrait
    on both platforms, iPhone-only (`TARGETED_DEVICE_FAMILY = 1`, `UIRequiresFullScreen`), extra
    Info.plist keys (`ITSAppUsesNonExemptEncryption`), and a generated `PrivacyInfo.xcprivacy` built
    from what the runtime and capabilities use.
16. **Dial with pauses** (in P-7/P-25 notes): `twinui_links::dial` strips everything but digits,
    `+`, `*` and `#`. It should keep `,` and `;` (RFC 3966 pause and wait), so an app's own
    dial string with an extension reaches the dialer.

### UPGRADE items (state carried over from the installed native app)

- **P-12: the ongoing countdown's channel.** twinui creates `emergency-search` (`T/emergency.rs:25`,
  `T/lib.rs:92`). Android's is `emergency_ongoing` (`A/emergency/CountdownService.kt:178`). After
  the update, the user's settings for that channel are lost and the old channel stays orphaned in
  system settings. Use `emergency_ongoing` and the `emergency:ongoing.*` texts.
- **P-13: alerts in flight across the update.**
  - iOS: the native app's pending requests `countdown-warning` and `countdown-expired`
    (`I/Emergency/CountdownNotifications.swift:8,38`) survive the update. twinui's `cancel_all`
    removes only its own prefix, so after Found or End in the twinui app the native "Time to call
    911" can still fire.
  - Android: the native alarms target `.emergency.CountdownAlertReceiver`, which no longer exists,
    so they are dropped. Delivered alerts (ids 100/101) stay in the shade, and tapping them opens
    the app at Home, not the emergency: twinui ignores the `open_emergency` extra.
  - Fix: a one-time removal of the legacy identifiers at first launch (framework item 4), and
    treat the legacy tap extra as an alert tap.
- **P-26: contacts permissions.** The merged manifest gains READ_CONTACTS and WRITE_CONTACTS
  (from `tw: twinui-contacts/android/AndroidManifest.xml`), which the native app dropped in de6fa54.
  The update would show a new permission prompt on import, and the Play data-safety and permissions
  listing change.
- **P-36: version and build.** The twinui app has `version = "1.3.3"`, `build = 13`
  (`twinui.toml`; `T/settings.rs:223`), the same as the native app's current `version.json`. The
  stores need a higher build than what's shipped, and the release workflows stamp `version.json`,
  which the twinui app never reads.
- **P-47: minSdk.** twinui defaults to 26; the native app is 24 (`android/app/build.gradle.kts:77`).
  Users on Android 7.0 and 7.1 would stop getting updates and stay on the native app.
- **P-50: release signing.** There is no twinui release workflow. The Android update must be
  signed with the same upload key, under Play App Signing (`TWINUI_KEYSTORE` must be that key). iOS
  needs the same bundle id, team and a provisioning profile with the time-sensitive capability.
  `POSTHOG_KEY` must be set when the Rust library is built (`option_env!`, `T/analytics.rs:19`), or
  release builds send nothing.

Verified to carry over (no gap): database path, photo paths and their iOS container-move
resolution, settings keys, device id/analytics identity, notification permission and prompt
state, alert channel ids, and launcher shortcuts (same `MainActivity` class). See "Verified OK".

## Gaps by area

### A. Startup, storage, errors

| ID | Gap | Native evidence | twinui evidence | Class | Fix | Size |
| --- | --- | --- | --- | --- | --- | --- |
| P-1 | **FIXED** (1c1d5f8 core `Store::failed`, 6b0fb24 app). The database can't be opened (folder can't be created, file can't be opened: full disk, permissions) and the app panics at launch. **Brief corrected:** neither native app shows an error *screen*. iOS opens a *failed* store whose every call throws, so each screen shows its existing save/load error (`I/Core/AppStore.swift:252-271`, `c5c2e96`). Android's `Store.open` throw rethrows from `opened.await()` and also crashes (`A/BackToSafetyApp.kt:75-95`). iOS is the reference. Migration failures already don't stop the open (`core/src/store/mod.rs:163-181`). | `I/Core/AppStore.swift:264-282` | `T/lib.rs:50-51` (`expect`) | CORE (+APP) | Add a core `Store` that is "failed with error E" (every call returns it) so the twinui app (and Android) can start on it the way iOS does. Then the screens' load/save failure paths (P-6, P-22) show it. | M |
| P-2 | **FIXED** (6b0fb24). No photo cleaner. After a new photo is saved, the old `profile_photo_*` files stay. Delete Account leaves the person's photos on disk. Picker temp files (`twinui_photo_*` in the cache) are never removed. | `A/BackToSafetyApp.kt:107`, `A/ui/PhotoFiles.kt`; `I/App.swift:29`, `I/UI/PhotoPicker.swift:176-183`; spec/storage.md (profile) | absent (`T/lib.rs:48-60`) | APP | `store.set_photo_cleaner(...)` in `start()`: delete `data_dir()/profile_photo_*` except `photo_file_name(keeping)`, and the picker's temp files. | S |
| P-3 | **FIXED** (0c17e5b): flusher and resetter wired; Delete Account resets the identity after account_deleted. Was: Analytics flush and reset aren't wired. A failed migration's `data_migrated` isn't sent at once (native flushes, because a queued event wouldn't survive the crash that may follow). Delete Account doesn't reset the PostHog identity. | `A/BackToSafetyApp.kt:155-156`, `A/settings/SettingsScreen.kt:127`; `I/PostHogSetup.swift` (flusher/resetter) | `T/analytics.rs:16-42`, `T/settings.rs:76-96`; `tw: twinui-posthog` has no flush/reset | FRAMEWORK (+APP) | Framework item 1. Then `Analytics::set_flusher`/`set_resetter`, and `Analytics::reset()` after a successful delete. | M |
| P-4 | **FIXED** (6b0fb24). **Session replay is on.** Both native apps turn it off because the screens show medical details, the safe word and phone numbers (docs/privacy-policy.md). | `A/BackToSafetyApp.kt:142-144`; `I/PostHogSetup.swift` (`sessionReplay = false`) | `T/analytics.rs:21` | APP | `session_replay: false`. | S |
| P-5 | **FIXED, one gap** (4cd293f): #[saved] onboarding fields, Profile edits and a pick answered after a restart. Gap: a process ended mid-onboarding reopens at Welcome (start() resets before twinui restores; twinui follow-up). Was: Left for twinui 0.4.0: a screen model's typed, unsaved state (Profile's edits, the onboarding steps' fields and picked photo) and a picker or cropper result that lands in a new process. Mid-onboarding, `start()` resets to Welcome (lane 1's `T/lib.rs`). Process death (the OS ends the app in the background). The native apps come back on the same screen with unsaved edits: the Compose back stack, `rememberSaveable` on Profile, the onboarding steps and the picked photo (5e73912, ca68112, 415b560, b720935). twinui doesn't set `restore_navigation`, so the app reopens at Home/Welcome, and screen models (Rust) are lost. A camera or cropper result that lands in a new process has no Rust callback. Rotation and font-size changes are fine (the models outlive the activity). | `A/profile/ProfileScreen.kt:167-169`; `A/onboarding/PhotoScreen.kt:23`, `ContactScreen.kt` (`rememberSaveable`); `A/ui/PhotoPicker.kt` (`cameraTarget`) | `twinui.toml [app]` (no `restore-navigation`); `T/profile.rs`, `T/onboarding.rs` models | FRAMEWORK (+APP) | `restore-navigation = true` (each screen loads in `on_enter` already), plus framework item 2 for model state and picker results. | L |

### B. Emergency screen

| ID | Gap | Native evidence | twinui evidence | Class | Fix | Size |
| --- | --- | --- | --- | --- | --- | --- |
| P-6 | **FIXED** (6b0fb24). **A failed read of the running emergency starts a new one** over it: new start, new incident, countdown reset (57e88e5). Native says "Couldn't Load the Emergency" with Retry and Back, reports `save_failed(emergency, load)`, and starts nothing. Missing test IDs `emergency-load-failed` and `emergency-load-retry`; unused strings `emergency:loadFailed.*` and `emergency:loading`. | `A/emergency/EmergencyScreen.kt:190-198, 286-293, 921`; `I/Emergency/EmergencyView.swift:134-145, 295-303` | `T/emergency.rs:72-85` (`.ok().flatten()` then create) | APP | Match on `Err`: report, set a `load_failed` state, and show the retry view with those IDs. Never create on `Err`. Keep the profile/places reads optional, after the critical one. | M |
| P-7 | **FIXED** (6b0fb24): recorded in the dialer's callback with `emergency_911_called_properties`; every dial goes through `dial_string` (opened as a `tel:` URI, not `twinui_links::dial`). No tap haptic: twinui-haptics has no light tap. **"911 called" is recorded even when no dialer opened** (an iPad, or no phone app): `emergency_911_called`, the `call_911` step ticked, and incident outcome `911_called`, all before dialing. Native does all three only once the dialer opened. Also `seconds_elapsed` comes from the countdown (capped at 900) instead of the core's `emergency_911_called_properties` (real elapsed time). Dialing also drops extensions: `twinui_links::dial` keeps only digits and `+*#`, so "555-1234 ext 12" dials 555123412 (9f83c87 `dialString`). No haptic on the tap. | `A/emergency/EmergencyScreen.kt:365-378`, `A/ui/Failures.kt` (`dial` returns opened, uses `dialString`); `I/Emergency/EmergencyView.swift:260-273`, `I/UI/Failures.swift:10-24` | `T/emergency.rs:269-280`, `T/analytics.rs:86-98`; `tw: twinui-links/src/lib.rs:80, 146-148` | APP (+FRAMEWORK) | Give `analytics::dial` an `on_opened` callback and record in it with `emergency_911_called_properties`. Dial `nijii_core::phone::dial_string(n)` (framework item 16 to keep `,`; until then `twinui_links::open` with a `tel:` URI). Applies to every dial: contacts, readout, MedicAlert. | S |
| P-8 | **FIXED** (076af83): Open Settings under the warning. Was: The Leave dialog doesn't warn when notifications are off, so the 5-minute and time-up alerts won't arrive. It has no "Open Settings" button. Test IDs `emergency-modal-leave-notifications-off` and `-settings`; string `modal.leave.notificationsOff`. | `A/emergency/EmergencyScreen.kt:176-181, 225, 242, 861-870`; `I/Emergency/EmergencyView.swift:605-610` | `T/emergency.rs:571-584` | APP (+FRAMEWORK) | Check `twinui_notifications::enabled()` when showing Leave (not in debuggable builds, as native skips test builds). Add the warning and the button (framework item 3). | S |
| P-9 | **FIXED** (6b0fb24). **Catch-up after a crash or restart.** At launch twinui calls `away().left(now)`. If the screen was showing when the process died or the phone went off, `emergency_away_from` becomes *now*, so an alert that came due meanwhile is never caught up, and nothing was scheduled to post it. Native calls `EmergencyAway.restarted` (time away counted from the start, the due alert posted at once) (4b034f8). | `A/emergency/BootReceiver.kt:30-46`; `core/src/emergency_away.rs:150-179` | `T/lib.rs:100-104`, `T/emergency.rs:614-622` | APP | In a new process with an active emergency, call `away().restarted(now)` instead of `left`, and post the returned alert at once (`Notifier` with `at_ms = now`, ids 1/2 so the framework's re-armed copy is replaced, not doubled). | S |
| P-10 | **FIXED** (6b0fb24). Tapping an alert. When the emergency is under Readout, twinui pushes a second Emergency. A failed read does nothing (native opens the screen, which then says it failed). There's no onboarding guard. | `A/App.kt:225-236` (`popBackStack("emergency")`); `I/App.swift:51-58` | `T/lib.rs:95-99` | APP | If `navigation::stack()` holds Emergency, `back()` until it's on top. Open on `Err` too. Skip before onboarding. | S |
| P-11 | **PARTIAL** (6b0fb24): layout, order, sizes and icons rebuilt. Left: the checkbox role and state (framework item 13), the colors that wait for P-44's tokens (timer purple, success green, primary text), icons twinui doesn't map (lightbulb.fill, tshirt.fill, doc.text.fill, bell.fill: nearest mapped ones used; the wearing row has none), the countdown's font scaling (P-42), and haptics on toggle and call. The screen's layout and accessibility are pre-redesign (0a4e791). Native: no warning icon by the title (red belongs to Call 911); Call 911 first, largest (72 dp, red, phone icon), Found second (green, check icon); Readout and Alert tiles with icons; the "wearing" card *after* the actions, compact with a shirt icon and the hint naming the emergency number; the timer label 14 sp white, a 10 dp track, a countdown that doesn't grow with font scale; step hints with a lightbulb icon (twinui writes "💡"); step rows have the Checkbox role and "Done"/"Not done" state (`emergency:checklist.done/notDone`); haptics on toggle and call. | `A/emergency/EmergencyScreen.kt:328, 341, 352, 408, 499-560, 614-680, 699`; `I/Emergency/EmergencyView.swift:369-445` | `T/emergency.rs:437-593`, `:164` | APP (+FRAMEWORK P-41) | Rebuild the view to match `spec/goldens/android/*/emergency-*.png` (light, dark, large text). | M |

### C. Notifications and alarms

| ID | Gap | Native evidence | twinui evidence | Class | Fix | Size |
| --- | --- | --- | --- | --- | --- | --- |
| P-12 ⚠ | **FIXED** (the channel id in 7ad6f1e; the texts in 6b0fb24). The ongoing countdown notification: channel id `emergency-search` vs `emergency_ongoing`; channel name `emergency:screenTitle` vs `emergency:ongoing.channel`; texts `screenTitle`/`timer.hintActive`/`alerts.expired.*` vs `ongoing.title`/`body`/`expiredTitle`/`expiredBody` (which name the emergency number). See UPGRADE. | `A/emergency/CountdownService.kt:44-52, 178` | `T/emergency.rs:25, 600-611`; `T/lib.rs:92` | APP | Use the native id and the `emergency:ongoing.*` keys. | S |
| P-13 ⚠ | **FIXED** (c44a951): cancel_legacy at each launch (Android 99/100/101, iOS countdown-*); a legacy tap opens the search. Was: Native-scheduled alerts and notifications survive the update (see UPGRADE): iOS pending `countdown-*` requests, Android shade ids 100/101, and the `open_emergency` tap extra. | `I/Emergency/CountdownNotifications.swift:8, 38-45`; `A/emergency/CountdownNotifications.kt:86, 134, 184-187` | `T/lib.rs:213-244`; `tw: twinui-notifications` (own prefix/ids) | FRAMEWORK (+APP) | Framework item 4, then a one-time cleanup at first launch. Treat the legacy extra as a tap. | S |
| P-14 | The status-bar icon is twinui's generic `twin_notification`. Native uses the warning glyph `ic_notification` (the emergency title's icon). | `A/emergency/CountdownNotifications.kt:189`; `res/drawable/ic_notification.xml` | `tw: twinui-notifications/android/res/drawable/twin_notification.xml` | FRAMEWORK | Framework item 5. | S |
| P-15 | Exact alarms: twinui declares `SCHEDULE_EXACT_ALARM` and asks once on Home (and in Settings). The native app has no exact-alarm permission and relies on the foreground service's wake lock. | `android/app/src/main/AndroidManifest.xml:6-9` | `T/home.rs:75-92, 280-294`; `T/settings.rs:36-43`; `tw: twinui-notifications` manifest | INTENTIONAL | Documented in `app/docs/exact-alarms.md` and `T/emergency.rs:1-7`. Before release, the Play Console's exact-alarm permission declaration has to be filled in. | — |

### D. Home

| ID | Gap | Native evidence | twinui evidence | Class | Fix | Size |
| --- | --- | --- | --- | --- | --- | --- |
| P-16 | **FIXED** (125f94b): on `readiness_checklist`, shown only when all three reads worked, each line opening its screen with the native analytics. The readiness card ("Ready for an emergency", "n of m ready", photo/description/contacts/alert circle/places lines with Add or Turn on) is missing. It's shown only when all three reads worked. | `A/home/HomeScreen.kt:262-282, 398-460`; `core/src/readiness.rs:81` | absent (`T/home.rs`) | APP | Port it on `nijii_core::readiness::readiness_checklist`, with the same navigation and analytics (`screen_viewed`, `destination_add_tapped`). | M |
| P-17 | **FIXED** (125f94b): the running layout, both counts with their failure subtitles, "Edit profile". The running-emergency button: native shows "EMERGENCY IN PROGRESS", a display-size countdown with "left", and "n/11 steps done" (`emergencyButton.timeLeft/stepsDone`). twinui shows a one-line subtitle. Missing too: the places count subtitle (`placesSaved`/`placesNone`), the contacts subtitle when the read failed (`contactsSubtitle`), and the profile button's "Edit profile" label. | `A/home/HomeScreen.kt:150-175, 209, 464-500` | `T/home.rs:119-140, 179-231` | APP | Match the redesigned home (`spec/goldens/android/*/home*.png`). | S |

### E. Onboarding

| ID | Gap | Native evidence | twinui evidence | Class | Fix | Size |
| --- | --- | --- | --- | --- | --- | --- |
| P-18 | **FIXED** (92e0cd0). Name: a failed save shows nothing (only `save_failed`). Native shows `common:saveFailed` under the fields. | `A/onboarding/NameScreen.kt:61` | `T/onboarding.rs:124-140` (marked `gap:`) | APP | Add an `error` field and show it. | S |
| P-19 | **FIXED** (92e0cd0): both checked; alert and stay, save_failed save/skip, no second tap while saving. Photo: a failed save on Continue *or Skip* is ignored and the flow moves on. Native stays on the step, alerts and reports `save_failed(onboarding_photo, save/skip)` (ac0f6df). There's no double-tap guard on Skip. | `A/onboarding/PhotoScreen.kt:95-131` | `T/onboarding.rs:193-212` | APP | Check both results; alert and stay. | S |
| P-20 | **FIXED** (92e0cd0): `Photo::Failed` and a failed keep alert with the native words and report save_failed(<screen>, photo) (error `PickerFailed`/`IoError`); the move runs on its own thread. iOS's camera-denied message (`profile:cameraPermission`) needs the picker to report a denial (twinui-photos answers `Failed`). A photo that fails (picker `Failed`, or `keep_photo` failing on a full disk) is silent. Native alerts `onboarding:photo.saveFailed` / `profile:errors.photoSaveFailed` and reports `save_failed(<screen>, photo)` (9ad1e92). iOS also says when camera access is denied (`profile:cameraPermission`). The file move/copy runs on the UI thread. | `A/ui/PhotoPicker.kt:58-72, 117-125`; `I/UI/PhotoPicker.swift` | `T/lib.rs:146-156`; `T/onboarding.rs:182-189`; `T/profile.rs:255-261` | APP (+FRAMEWORK item 6) | Handle `Photo::Failed` and a `None` from `keep_photo`. Do the copy off the UI thread. | S |
| P-21 | **FIXED** (92e0cd0). Contact step: no "at least three digits" check (`onboarding:contact.phoneInvalid`, `is_usable_phone`, b357f4b). A retry after a failed `complete_step`, or Back then Continue, adds a second contact (native keeps `savedId` and updates). | `A/onboarding/ContactScreen.kt:76-94` | `T/onboarding.rs:378-410` | APP | Validate with `nijii_core::phone::is_usable_phone`, and keep the saved id in the model. | S |

### F. Profile and photos

| ID | Gap | Native evidence | twinui evidence | Class | Fix | Size |
| --- | --- | --- | --- | --- | --- | --- |
| P-22 | **FIXED** (92e0cd0). **A failed profile read gives an empty form, and Save then overwrites the stored profile** (name, medical details, photo) (6f27b32). Native shows "Couldn't Load the Profile" with Retry, keeps Save disabled, and reports `save_failed(profile, load)`. Test IDs `profile-load-failed` and `profile-load-retry`; strings `profile:loadFailed.*`. | `A/profile/ProfileScreen.kt:178-200, 238, 274-277` | `T/profile.rs:63-64` (`unwrap_or_default`) | APP | Keep `Err` apart from `None`; add the failed view; disable Save. | M |
| P-23 | **FIXED** (92e0cd0): `pick_with(…, PickOptions { max_side: Some(1024) })` (twinui 0.3.0). Photos aren't capped. Native crops to at most 1024 px on a side (Android) and saves at most 1024 px (iOS, b7d8fbe), so a 50 MP original doesn't become a huge file and bitmap. twinui saves the full-resolution crop. | `A/ui/PhotoPicker.kt:35, 85-87`; `I/UI/PhotoPicker.swift` | `tw: twinui-photos/android/.../TwinPhotos.kt` `options()`; `ios/TwinPhotos.swift:46-53` | FRAMEWORK | Framework item 6. | S |
| P-24 | **FIXED** (92e0cd0): the save runs off the UI thread with "Saving..." and Save off; the calendar button is labelled. `profile-date-apply`/`-cancel` are iOS-only in `spec/testids.json` (native Android uses the platform dialog too); twinui's iOS date sheet has no IDs for its buttons, and no Maestro flow uses them. Small items. Save runs on the UI thread with no "Saving..." state (`profile:saving`) or disabled button. The date picker is the platform dialog, with no `profile-date-apply`/`-cancel` test IDs (used by `ProfileScreenTest` and `LargeTextLayoutTest` on Android only, not by the Maestro flows). There's no `fields.dateOfBirthPicker` label on the calendar button. | `A/profile/ProfileScreen.kt:208-245`; `A/ui/Forms.kt` (date modal) | `T/profile.rs:148-218, 340` | APP | Add the saving state and label. Note the test-ID difference in `spec/testids.json`, or add the IDs if the framework date dialog can carry them. | S |

### G. Contacts

| ID | Gap | Native evidence | twinui evidence | Class | Fix | Size |
| --- | --- | --- | --- | --- | --- | --- |
| P-25 | **FIXED** (92e0cd0). No "three digits" validation (`contacts:errors.phoneInvalid`). | `A/contacts/ContactsScreen.kt:163` | `T/contacts.rs:193-205` | APP | `is_usable_phone` before saving. | S |
| P-26 ⚠ | **FIXED** (92e0cd0): `twinui_contacts::pick_phone` with `default-features = false`; the merged release manifest has no contacts permission and the iOS Info.plist no `NSContactsUsageDescription` at first; App Store Connect then rejected 1.5.1 build 66 (ITMS-90683) because twinui-contacts' Swift compiles CNContactStore whatever its features, so the app declares the native app's string again in `[ios] info`, as native iOS always did (the prompt never shows: the app never asks). Android import asks for READ_CONTACTS and WRITE_CONTACTS, then picks a *contact* and takes its first number. Native uses the system phone picker (a one-time grant, no permission, the user picks the number) and declares no contacts permission (de6fa54). iOS is the same on both sides (`CNContactPickerViewController`, no permission). | `A/contacts/ContactsScreen.kt:208-232`; `android/app/src/main/AndroidManifest.xml:15-16` | `T/contacts.rs:128-163`; `tw: twinui-contacts/android/AndroidManifest.xml`, `TwinContacts.kt:45, 66` | FRAMEWORK | Framework item 7. The "open settings" `gap:` in `T/contacts.rs:156` then goes away on Android. | M |
| P-27 | **FIXED** (92e0cd0). The "Add a backup contact" prompt when there's exactly one contact (`secondContact.*`) and the "Importing..." state are missing. | `A/contacts/ContactsScreen.kt:309, 371-389, 220` | absent | APP | Add both. | S |
| P-28 | **FIXED** (620de93): Move up / Move down actions on the handle. Was: "Move up"/"Move down" wait for twinui 0.4.0's custom actions. Accessibility: the reorder handle is labelled "Reorder {name}", with "Move up"/"Move down" actions (drag-only in twinui). The call and edit buttons are "Call {name}"/"Edit {name}". | `A/contacts/ContactsScreen.kt:355-366, 384-392` | `T/contacts.rs:355-372` | FRAMEWORK (+APP) | Framework item 8 for the actions; `label:` for the buttons now. | S |

### H. Places

| ID | Gap | Native evidence | twinui evidence | Class | Fix | Size |
| --- | --- | --- | --- | --- | --- | --- |
| P-29 | **FIXED** (125f94b). "Open in Maps" does nothing on iOS: twinui opens `geo:0,0?q=…` on both platforms; iOS opens `maps:?q=…`. | `A/destinations/DestinationsScreen.kt:235`; `I/Destinations/DestinationsView.swift:188` | `T/destinations.rs:269-274` | APP | `cfg!(target_os = "ios")` picks the `maps:` URL. | S |
| P-30 | The place detail is a centered modal; native shows a bottom sheet. | `A/destinations/DestinationsScreen.kt` (detail sheet) | `T/destinations.rs:4` (marked `gap:`) | FRAMEWORK | Framework item 9. | M |
| P-31 | **FIXED** (125f94b) in the twinui app (the label, and the parse; "[Type:]" no longer fails there). No "Edit {name}" label on a place's card (`destinations:editName`). `parse_other_label` slices bytes at 7 and panics on a user-typed "[Type:é…" note (a Rust-only crash). Both apps also fail on "[Type:]"; see "Shared defects". | `A/destinations/DestinationsScreen.kt:116-122, 301` | `T/destinations.rs:510-518` | APP | Add the label; slice with `strip_prefix("[Type:")` and `find(']')` on the rest. | S |

### I. Readout

| ID | Gap | Native evidence | twinui evidence | Class | Fix | Size |
| --- | --- | --- | --- | --- | --- | --- |
| P-32 | **FIXED** (f778a16): script blanks as chips in Text spans. Was: The 911 script's blanks ("[fill in location]") aren't highlighted. Native renders the core's script parts with bold, tinted blanks (`build_script_parts`, 1339a1d). twinui shows the plain `build_script` string. | `A/readout/ReadoutScreen.kt:157, 212-225`; `I/Readout/ReadoutView.swift` | `T/readout.rs:149-151` | FRAMEWORK (+APP) | Framework item 10, then render `readout::build_script_parts`. | S |
| P-33 | **FIXED** (125f94b): an alert with the toast's words. A failed copy is silent. Android toasts `copyFailed: copyScriptFailed/copyDetailsFailed`; iOS's copy can't fail. | `A/readout/ReadoutScreen.kt:160-167` | `T/readout.rs:163-177` | APP | Alert when `clipboard::copy` returns false. | S |
| P-34 | **FIXED** (125f94b). The contacts' call buttons aren't labelled "Call {name}". The rest of the redesigned layout is in P-43 (contacts before the person's details, section icons, the Silver Alert card). | `A/readout/ReadoutScreen.kt:441-447` | `T/readout.rs:361-372` | APP | `label:` on the buttons. | S |

### J. Settings and Delete Account

| ID | Gap | Native evidence | twinui evidence | Class | Fix | Size |
| --- | --- | --- | --- | --- | --- | --- |
| P-35 | **FIXED** (125f94b): the words, `abbreviate_id` with a copy icon and its action label, the heading, the danger card, `DATABASE_VERSION`. The heading isn't marked as one until twinui has the trait (P-40). The support details show raw values: platform `android`/`ios` (`std::env::consts::OS`) and theme `dark`/`light`, where native shows words (`sections.about.platformAndroid/Ios`, `themeOptions.*`). The full UUID shows instead of `abbreviate_id` with a copy icon (`sections.about.copyDeviceId`). The "Support details" heading (`sections.about.diagnostics`) is missing, and so is the danger card's styling. | `A/settings/SettingsScreen.kt:183-210` | `T/settings.rs:207-216` | APP | Use the strings, `nijii_core::…::abbreviate_id`, and the heading. | S |
| P-36 ⚠ | **FIXED** (c16860e): the installed version and build (platform::app_version/app_build); the release workflow stamps them (PR #20). Was: toml's `[app]` version and build (build.rs), the same values the CLI builds into the app, so it can't disagree with what was built. Left: the release workflows stamping twinui.toml (P-50), and the installed version at runtime once twinui v0.3.0 has it. The version shown and shipped is hard-coded (see UPGRADE). | `version.json`; `android/app/build.gradle.kts:81-82`; `ios/project.yml:56-63`; `A/settings/SettingsScreen.kt` `versionLabel()` | `twinui.toml [app]`; `T/settings.rs:129, 223` | FRAMEWORK (+APP) | Framework item 11. The app reads the build number from the same source, not a constant. | S |
| P-37 | **WON'T FIX for now**: the twinui app's Maestro flows run debuggable builds (native's run release builds with test seams), so unlocking developer mode in debuggable builds would make `settings-dev-mode.yaml` fail. Revisit if the flows move to release builds. Developer mode starts unlocked in debug builds on Android (the language switch visible at once). twinui always needs 7 taps. | `A/settings/SettingsScreen.kt:92` | `T/settings.rs:19` | APP | `dev_mode: debuggable()` at load. | S |
| P-38 | **DOCUMENTED** (debug builds only while Spanish isn't shipped): the twinui app keeps the OS per-app language. Reading `language_preference` at start belongs in `T/lib.rs` (lane 1) before Spanish ships. Language: native stores the choice in `language_preference` and reads it at launch (Spanish honoured only in debug). twinui uses the OS per-app language and never reads the stored key. Affects debug builds only while Spanish isn't shipped. | `A/App.kt:120-124, 285-290` | `T/settings.rs:120-126` | APP | Read `LANGUAGE_PREFERENCE` once at start, or note the difference in this doc when Spanish ships. | S |

### K. Analytics

All 43 events in `spec/analytics-events.json` are sent; the core sends `countdown_alert`,
`data_migrated`, `emergency_resumed` and `notifications_permission`. The differences are in
properties and timing, covered in P-3, P-4, P-6, P-7 and this row:

| ID | Gap | Native evidence | twinui evidence | Class | Fix | Size |
| --- | --- | --- | --- | --- | --- | --- |
| P-39 | **PARTIAL** (6b0fb24): `exact_alarms` documented in docs/ANALYTICS_EVENTS.md; `prewarmed` needs the framework's first-frame time to know about prewarm. `app_ready`: iOS sends `prewarmed` (and times a prewarmed launch from app init); twinui doesn't. twinui adds `exact_alarms`, which neither native sends (harmless, but undocumented). | `I/Core/LaunchReport.swift:18-31`; `A/App.kt:196-204` | `T/lib.rs:71-79` | APP | Document `exact_alarms` in the spec; `prewarmed` needs the framework's first-frame time to know about prewarm (small framework follow-up). | S |

### L. Accessibility (beyond P-11, P-28, P-34)

| ID | Gap | Native evidence | twinui evidence | Class | Fix | Size |
| --- | --- | --- | --- | --- | --- | --- |
| P-40 | **FIXED** (bf18b9e): headings on Home and Settings. Was: No headings: native marks the readiness title and the support details title as headings. | `A/home/HomeScreen.kt:413`; `A/settings/SettingsScreen.kt:194` | twinui has no heading trait | FRAMEWORK | Framework item 12. | S |
| P-41 | **FIXED** (1ae47dc): checked: and value: "Done"/"Not done". Was: Emergency steps aren't checkboxes to TalkBack/VoiceOver (role, checked state, "Done"/"Not done"). | `A/emergency/EmergencyScreen.kt:697-701` | `T/emergency.rs:511-530` | FRAMEWORK | Framework item 13. | S |
| P-42 | **FIXED** (51d9077): 56/64 on the emergency screen and display size on Home, both at `max_scale = 1.01`, the least twinui allows (it refuses 1, "can't turn that off"). A framework change to allow 1 would make it exact. Large text: the native countdowns (emergency timer, home's running countdown) don't scale with font size, because at large text they pushed the checklist below the fold. twinui's `countdown` style scales to 1.3×. | `A/emergency/EmergencyScreen.kt:509-513`; `A/home/HomeScreen.kt:484-488` | `theme.toml:130` | APP | `max_scale = 1` if the DSL allows it (its test says scaling can't be turned off, so check), or the smallest it allows. | S |

### M. Visual

| ID | Gap | Native evidence | twinui evidence | Class | Fix | Size |
| --- | --- | --- | --- | --- | --- | --- |
| P-43 | **PARTIAL** (125f94b): Lane 2 (92e0cd0, 42b62d4): the shared `ScreenHeader`/`SaveHeader` is the native top app bar, and Onboarding, Profile and Contacts follow the redesign; "Lane 2 visual notes" below says what still differs. Home, Settings, Readout and Places (lane 3) match the goldens in light, dark and large text apart from Readout's script blanks (P-32) and its large-text contact row (native stacks the call button under the name when they don't fit; twinui has no fits-or-stack layout), icon mappings (`mappin.and.ellipse` is PinDrop, not Place; no `doc.text.fill`, `lightbulb.fill`, `timer`, `iphone`), and large-text line heights that grow more than native's (Home's settings row ends 47 dp lower). The UI redesign (PR #10 "hill-climb-95", 0a4e791) covered every screen on both platforms: Welcome, onboarding, Home, Emergency, Readout, Contacts, Places, Profile, Settings, the shared cards, forms, header and the 48 dp touch targets. `spec/goldens/android/{light,dark,large-text}` were re-blessed. twinui is pre-redesign everywhere. | 0a4e791 (Android and iOS files, about 3,000 lines); `spec/goldens/` | all of `T/*.rs` | APP | Per screen, in the lane that owns it, held to the goldens with `app/ui-states` + `datasets`. | L |
| P-44 | **FIXED** (51d9077): palette and roles regenerated from `spec/design-tokens.json`, held to it by `tests/design_tokens.rs`. New roles: `primary_text`, `icon_container`, `divider`, `border_focused`, `error_fill`, `error_dark`, `error_text`, `success_text`, `warning_fill`, `caution`, `emergency_sweep`, `tertiary_container`/`on_tertiary_container`, `danger_card`/`danger_border`, `callout_bg`/`callout_border`; `error`, `warning` now follow the mode (text and icons), `success` stays the fixed fill. `theme.toml` has the old palette: success `#22C55E`→`#15803D`; error `#EF4444`→`#DC2626` (+ `errorDark #B91C1C`, `errorText`); warning `#B45309` light; dark background `#0A0A0A`→`#121212`; card and surface; dark `textSecondary` `#A3A3A3`→`#C8C8C8`; dark `textOnPrimary` `#2A1A52`; `inputPlaceholder #555555`; new `timer`, `primaryText`, `iconContainer`, `tertiaryContainer`/`onTertiaryContainer`. The new values are mostly contrast fixes. | `git diff 6a8ef35 HEAD -- spec/design-tokens.json` | `theme.toml:23-90` | APP | Regenerate the palette and roles from `spec/design-tokens.json`. | M |
| P-45 | **PARTIAL** (125f94b): Onboarding's are icons too (92e0cd0). Home's and Settings' emoji are icons (Settings' System is a gear until twinui maps `iphone`); the rest are lane 2's and lane 1's screens. Emoji used as icons (⏱️ 📋 🔒 ☀️ 🌙 📱 📷 📞 📍 💡) where native draws SF Symbols / Material icons (`spec/icons.json`). | `A/onboarding/WelcomeScreen.kt`, `A/home/HomeScreen.kt:158, 169`, `A/onboarding/PhotoScreen.kt:99` | `T/onboarding.rs:83-97, 229`; `T/home.rs:225-228`; `T/emergency.rs:164` | APP | `Icon("…")` with the `spec/icons.json` names. | S |
| P-46 | **BLOCKED (FRAMEWORK)**: twinui insets the one opaque `assets/icon.png` (white corners, which iOS needs) on `icon-background`, so a purple background shows a white square inside purple. It needs an Android-only adaptive foreground (native's `ic_launcher_foreground` has transparent corners) or the CLI flattening a transparent icon onto `icon-background` for iOS. The Android launcher icon's background is white; native's adaptive background is purple `#65276C` (same art). The splash: native shows the logo on white; twinui shows the icon on the theme background. | `res/values/colors.xml`, `res/mipmap-anydpi-v26/ic_launcher.xml`, `res/values/styles.xml` | `twinui.toml` `icon-background = "#FFFFFF"` | APP | `icon-background = "#65276C"`. Accept the splash difference or note it. | S |

#### Lane 2 visual notes (Onboarding, Profile, Contacts and the shared header)

Captured with `maestro/capture.sh` (light, dark, large text) on an API 36 emulator and compared
with `spec/goldens/android` by `maestro/fidelity.py` (it holds the native app to marks, so its
FAIL lines are a measure here, not a verdict). The largest layout difference per state, light:
Welcome, Name, Photo and Contact 0 to 0.8 dp (pixels 1.2 to 4.6 %); Profile 2.6 dp; Contacts list
6.9 dp; Places' header 3.0 dp. What still differs:

- Icons twinui doesn't map: the back control is `chevron.left` (native draws Material's
  ArrowBack); the backup prompt uses `person.fill` (native `person.badge.plus`); Welcome uses
  `clock.fill` for `timer` and the theme row `gearshape` for `iphone`; the reorder handle is
  `line.3.horizontal` (native the drag-indicator dots).
- Welcome in dark mode: native draws the logo at 85 % brightness (`LOGO_DARK`), twinui at full
  (dark 12.6 % of pixels differ, light 4.6 %). An overlay needs a theme role that is clear in
  light and `black@15%` in dark (`theme.toml`, lane 3). Welcome's logo shrinking on short
  screens isn't ported either.
- Contact form: native's `ChipGrid` makes every role chip as tall as the tallest, and its
  "Primary Caregiver" wraps to two lines, so the grid is 21 dp taller and "Notify in Emergency"
  23 dp lower. twinui's chips are each their own height (no equal-height grid).
- Add Contact / Import are 56 dp tall, native 59 (native's Import border adds to its height).
- Large text: the fields sit 15 to 28 dp lower on Name, Contact and Profile, from line heights
  that grow more than native's (the same as lane 3's screens).
- Disabled looks: Save while saving or before the profile loads is `enabled: false` (half
  opacity) where native switches to `primary_light`; a not-ready Continue has the light colors
  and ignores taps, but isn't marked disabled to TalkBack/VoiceOver.
- The on/off switch on the contact form is drawn (Material 3 sizes and colors), not the
  platform's Switch; it's read as checked/unchecked through `checked:`.
- No `ButtonRowOrStack`: native stacks Profile's Take/Choose Photo when they don't fit side by side;
  twinui keeps them in a row (at 1.3x they still fit on both).

### N. Platform, build, release

| ID | Gap | Native evidence | twinui evidence | Class | Fix | Size |
| --- | --- | --- | --- | --- | --- | --- |
| P-47 ⚠ | **DECIDED** (owner, 2026-12): min-sdk 26 (Android 8), not the native app's 24. Phones on Android 7.x keep the native app and get no further updates. Was: minSdk 26 vs 24 (see UPGRADE). | `android/app/build.gradle.kts:77` | `tw: twinui-cli/src/project.rs:132` (default 26) | FRAMEWORK | Framework item 14; owner decision. | S |
| P-48 | **FIXED** (92e0cd0): `orientation = "portrait"`, `[ios] devices = "iphone"`, `full-screen = true` (twinui 0.3.0); checked in the generated manifest and project. Orientation and device family: native is portrait-only on both (`screenOrientation="portrait"`; `UISupportedInterfaceOrientations` portrait) and iPhone-only, full screen (`TARGETED_DEVICE_FAMILY 1`, `UIRequiresFullScreen`). twinui rotates, and leaves the iOS device family unset (check the generated project: XcodeGen may default to iPhone and iPad, which adds iPad to the App Store listing). | `AndroidManifest.xml:30-32`; `ios/project.yml:83-84, 98` | `tw: twinui-cli/src/android.rs:530-533`, `ios.rs` | FRAMEWORK | Framework item 15. | S |
| P-49 | **FIXED** (92e0cd0): `[ios] info` and `[ios.privacy]`; the generated `PrivacyInfo.xcprivacy` has the native one's tracking, collected types and the three required-reason APIs. iOS `ITSAppUsesNonExemptEncryption = false` (each TestFlight upload asks otherwise) and `PrivacyInfo.xcprivacy` (required-reason APIs: UserDefaults CA92.1, file timestamp C617.1, system boot time 35F9.1) aren't generated. | `ios/project.yml:85`; `I/PrivacyInfo.xcprivacy` | `tw: twinui-cli/src/ios.rs` | FRAMEWORK | Framework item 15. | S |
| P-50 ⚠ | No release workflow for the twinui app. Signing continuity and the build-time `POSTHOG_KEY` (see UPGRADE). | `.github/workflows/android-release.yml`, `ios-release.yml` | `.github/workflows/twinui.yml` (check only) | N/A | Release prerequisite, outside parity: add release jobs that build `app/` with the existing secrets. | M |

### O. Test IDs (`spec/testids.json`)

All 193 IDs and placeholders were checked against `T/*.rs`. Missing:

| IDs | Covered by |
| --- | --- |
| `emergency-load-failed`, `emergency-load-retry` | P-6 |
| `emergency-modal-leave-notifications-off`, `emergency-modal-leave-notifications-settings` | P-8 |
| `profile-load-failed`, `profile-load-retry` | P-22 (**FIXED**, 92e0cd0) |
| `profile-date-apply`, `profile-date-cancel` | P-24 (platform dialog) |

None of the Maestro flows uses them (only Android unit tests do), so `scripts/flows` passing
doesn't show these gaps. twinui adds `home-alarms-*`, `settings-allow-alarms` and
`settings-device-id-value` (P-15).

### P. i18n

- Only English ships (`shipped = ["en"]`), with Spanish in debug builds, as native.
- Catalog keys native uses and twinui doesn't are all covered by the gaps above:
  - `emergency:loadFailed.*`, `loading`, `modal.leave.notificationsOff`, `ongoing.*`,
    `checklist.done/notDone`
  - `home:readiness.*`, `emergencyButton.stepsDone/timeLeft`, `quickActions.places*`, `editProfile`
  - `onboarding:contact.phoneInvalid`, `photo.saveFailed`
  - `profile:loadFailed.*`, `saving`, `errors.photoSaveFailed`, `fields.dateOfBirthPicker`,
    `cameraPermission` (iOS)
  - `contacts:errors.phoneInvalid`, `secondContact.*`, `actions.*Name`, `moveUp/moveDown`,
    `importing`, `loading`
  - `destinations:editName`, `loading`
  - `readout:copyFailed`, `copyScriptFailed`, `copyDetailsFailed`
  - `settings:sections.about.diagnostics`, `platformAndroid/Ios`, `copyDeviceId`
  - `common:loading`, `dismiss`, `importing`
- Hard-coded user-facing text in twinui: only the language names "English"/"Español" (native
  hard-codes them too) and the emoji icons (P-45).
- The iOS permission strings are the same English text on both sides (`twinui.toml [photos]`,
  `[contacts]`).

## Commit by commit (`git log --no-merges 6a8ef35..2e2a6e6`, oldest first)

| Commit | What | twinui |
| --- | --- | --- |
| 93db083 | Store: `@Throws`, multi-step writes in one transaction | N/A: core and Kotlin; twinui calls the same core. |
| bb6d72e | Time away after expiry starts at leaving; `isActive` dropped | Has it (core `EmergencyAway`). |
| 9f83c87 | `dialString` keeps extensions | **Gap P-7** (twinui-links drops `,`). |
| fec9f37 | Cancellation passes through store error handling | N/A: Kotlin coroutines. |
| f684885 | Unreadable DB doesn't stop the open; Analytics can flush | Open: has it (core). Flush: **gap P-3**. |
| 7a15c1b | Android: failed migration no longer crash-loops; DB lives with the process | Has it (seed result ignored; the store is process-wide). |
| 418838d | Ignore agent worktrees | N/A. |
| a8d8404 | Session replay off; failed migrations flushed; one emergency screen | **Gaps P-4, P-3, P-10.** |
| 66fa24a | One channel per alert, vibration on it | Has it (same ids and patterns, `T/lib.rs:85-93`). |
| 638be57 | An ended emergency stays ended; its end recorded | Has it (`active = None` guards, `record(…, ended)`). |
| 6a99b09 | Don't adopt a half-created RN DB | Has it (core). |
| 3a9a312 | Capped crop, off-thread loader, files removed with the account | Loader: has it (framework downsamples). Cap: **P-23**. Removal: **P-2**. |
| 305b40f | Gregorian dates; today from AppClock | Has it (`T/lib.rs:192-201` on AppClock). |
| b357f4b | A phone needs three digits; onboarding Continue saves once | **Gaps P-21, P-25.** |
| de6fa54 | System phone picker; READ/WRITE_CONTACTS dropped | **Gap P-26.** |
| b7d8fbe | iOS photos downsampled, saved ≤1024 px, cleaned with the account | Display: has it. Size: **P-23**. Cleaning: **P-2**. |
| e0eac50 | iOS countdown alerts time-sensitive | Has it (`time_sensitive: true`, entitlement from twinui-notifications). |
| 4894c88 | iOS DB and photos out of iCloud/computer backups | Has it (twinui excludes Documents and Application Support at every launch). |
| 00070c8 | Readout and SMS time labelled as the search's start | Has it (shared catalog and core). |
| b0c3de5 | Unknown-time blank still asks when last seen | Has it (core `build_script`). |
| 8a7903e | One `ProfileField` list, typed `updateProfile` | N/A: twinui writes the whole entity through the same core; same result. |
| c249de6 | Crop through FileProvider; missing-time hint asks for last-seen time | FileProvider: N/A (framework cropper). Hint: has it (core `missing_script_details`). |
| 10c3a0c | Screens save through `ProfileField` | N/A (as 8a7903e). |
| 8ac01d4 | Backup exclusion tests | N/A: tests. |
| 4b034f8 | `EmergencyAway.restarted` after a phone restart | **Gap P-9** (twinui calls `left`). |
| 751c278 | Ongoing countdown notification, Doze, picked up after restart | Has it through twinui-notifications; channel and texts **P-12**. |
| fdadb3f | Docs describe the native apps | N/A. |
| ac307b4 | PARITY_PLAN moved | N/A. |
| a2ab57e | Shared DATABASE_VERSION, step count, error colors; iOS keys from Store | Step count: has it (`STEP_IDS.len()`). Error colors: **P-44**. Schema version: hard-coded `SCHEMA_VERSION = 2` in `T/settings.rs:13` (use `nijii_core::DATABASE_VERSION`; folded into P-35). |
| 7ae4c7e | `ActiveEmergency.startedAtMs` parsed once | Has it (`started_at_ms()`). |
| ecceeb5 | Shared `photoFileName` | Has it for display (framework resolves by name); **P-2** for cleaning. |
| 9b5682d | Alerts through `showAlert`; OK/Keep Editing from common.json | Has it (`twinui::dialog` with catalog words). |
| 57e88e5 | 911 recorded only when the dialer opened; failed read never replaces; warn when notifications off | **Gaps P-7, P-6, P-8.** |
| fd15890 | CLAUDE.md rules | N/A (they apply to the fix lanes). |
| 6bafba2 | i18n words for asking to allow exact alarms | Has it: twinui is the only UI that uses them (P-15). |
| 7e6e99e | Baseline Profile | N/A: twinui generates its own. |
| 8e88c62 | Baseline Profile docs; scroll benchmark | N/A. |
| ca68112 | A photo survives the app being reclaimed mid-flow | **Gap P-5.** |
| 415b560 | Photo recreation tests | N/A: tests (behaviour in P-5). |
| 0a4e791 | PR #10 UI redesign ("hill-climb-95") | **Gap P-43** (and P-11, P-17, P-45). |
| b720935 | Camera photo survives being reclaimed | **Gap P-5.** |
| 6f27b32 | Profile failed read: error with Retry, Save disabled | **Gap P-22.** |
| 5e73912 | Profile keeps unsaved edits when recreated | Config changes: has it (Rust model). Process death: **P-5**. |
| ac0f6df | Onboarding photo: failed save on Continue/Skip shows the error and stays | **Gap P-19.** |
| 9ad1e92 | Picked photo saved off the main thread; failure shown and reported | **Gap P-20.** |
| d9c2fb7 | Spec: vectors, strings, contracts | N/A: core and spec (twinui uses them). |
| f979bc7 | FFI `dialString`, `isUsablePhone`, `abbreviateId`, step count | twinui calls the core directly: `dial_string` **P-7**, `is_usable_phone` **P-21/P-25**, `abbreviate_id` **P-35**. |
| a3805d4 | FFI `ProfileField`, transactions, test seams, `restarted` | N/A (core); `restarted` **P-9**. |
| 1339a1d | 911 script in parts; start said as today/yesterday | Today/yesterday: has it. Parts: **P-32**. |
| fc56c88 | Docs: PhotoCleaner is a foreign trait | N/A (behaviour in P-2). |
| 8da4db2 | Android on the ported core | N/A: plumbing (behaviours under their own commits). |
| 9eae1a0 | iOS on the ported core | N/A: plumbing. |
| 565cdc7 | Harness pins the keyboard | N/A. |
| c5c2e96 | iOS: an unusable database opens and fails at every call | **Gap P-1.** |
| b0ececc | Upgrade test dismisses the catch-up modal | N/A: test. The twinui app needs its own upgrade test from the native app (P-12, P-13). |
| 6170222 | Baseline Profile regenerated | N/A. |
| 2e2a6e6 | Public-repo hygiene | N/A. |

## Verified OK (checked, no gap)

- **Database:** `data_dir()/SQLite/nijii.db`, where `data_dir()` is Android `filesDir` and iOS
  Documents (`tw: twinui/src/platform.rs:69-75`). The same file as native (`spec/storage.md`), so
  the update keeps the data. The schema and migrations are the shared core's.
- **Photos:** `data_dir()/profile_photo_<ms>.jpg` stored as `file://`, as native. iOS resolves a
  stale container path by file name (`tw: twinui/ios/TwinPhoto.swift:28-35`), as native's
  `loadPhoto`.
- **Settings and identity:** `theme_preference`, `notifications_prompted`,
  `exact_alarms_asked` (twinui-only), `emergency_away_from` and `device_id` go through the same
  core keys. The PostHog identity is the stored device id on both, so analytics continuity holds.
- **Alert channels:** `emergency_countdown_warning` and `_expired`, their catalog names and
  vibration patterns are identical. They are time-sensitive on iOS, with the entitlement generated.
- **Launch component:** the app id and the `.MainActivity` class name are the same, so launcher
  icons and shortcuts survive the update.
- **Re-arming:** BOOT_COMPLETED and MY_PACKAGE_REPLACED re-arm the alerts and restore the ongoing
  notification (`tw: twinui-notifications` BootReceiver). An emergency running across the update
  is re-armed without opening the app (apart from P-9 and P-13).
- **Emergency:** ended stays ended; a save failure alerts once and reports. Leaving re-arms from
  the screen's own state when the save failed (better than native). The catch-up dialog on return
  works. The SMS alert (normalized recipients, `emergency_sms_result` and
  `emergency_contacts_alerted`, the error dialog) and `dial_failed` with its alert match.
- **Readout text:** the script, "today/yesterday", the missing-details hint (including the
  last-seen time), the copy block, the vehicle note and the Silver Alert all come from the core
  with the shared catalog.
- **Analytics:** all 43 events in `spec/analytics-events.json` are emitted; screen views by RN
  route path and the onboarding step views match (`T/analytics.rs:100-149`).
- **iOS backup:** Documents is excluded from backup. On Android twinui excludes everything; native
  backs up only shared preferences, so user data is equally kept off backups.
- **Recreation:** rotation and font-size changes keep all screen state (the models live in Rust).
- **Test seam:** the `backtosafety://` clock links work in debuggable builds only, as native's
  test-seam builds.

## Shared defects noticed (both native apps too; not parity items)

- `parseOtherLabel` throws on a note that begins with "[Type:]" (substring 7..6), in both apps and
  twinui (`A/destinations/DestinationsScreen.kt:118-122`, `T/destinations.rs:510-518`).
- Android's Home, Contacts and Readout call some store reads outside `runCatchingCancellable`
  (e.g. `A/home/HomeScreen.kt:48`, `A/contacts/ContactsScreen.kt:44-46`). A failing read there
  crashes, where iOS shows defaults. With P-1 fixed in the core, the twinui app should follow iOS.
