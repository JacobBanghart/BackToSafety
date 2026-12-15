# Store assets

What the Google Play and App Store listings show for the first public release (1.3.3, build 13).
The copy is in `docs/google-play-listing-template.md`; its shot list is what the screenshots follow.

Everyone in them is made up: "Margaret Ellis" (Maggie), her contacts with 555-01xx numbers, and
generic places. Her picture is a drawing (`source/margaret.jpg`, from `scripts/portrait.py`), not a
photo of anyone.

## Files

| File | What it is |
| --- | --- |
| `screenshots/android/01-welcome.png` … `08-places.png` | Play phone screenshots, 1080×2400, light mode |
| `screenshots/ios-6.9/01-welcome.png` … `08-places.png` | App Store 6.9" iPhone screenshots, 1320×2868, light mode |
| `graphics/play-icon-512.png` | Play's 512×512 app icon: `app/assets/icon.png`, scaled |
| `graphics/feature-graphic-1024x500.png` | Play's feature graphic: the logo, the name and the short description on the brand purples (`spec/design-tokens.json`) |
| `source/margaret.jpg` | The drawn profile picture the screenshots use |
| `scripts/graphics.py` | Draws both graphics (Pillow) |
| `scripts/portrait.py` | Draws `source/margaret.jpg` (Pillow) |
| `flows/` | Maestro flows that seed the data and walk to each screen (below) |

The eight screenshots, the same on both platforms:

1. `01-welcome`: onboarding's first screen
2. `02-home`: Home, ready for an emergency
3. `03-emergency`: a search under way: the countdown, two steps done, what she's wearing
4. `04-checklist`: the search's checklist, with the saved places to check
5. `05-readout`: Emergency Info, with the 911 call script open
6. `06-profile`: the profile, with her picture
7. `07-contacts`: three contacts
8. `08-places`: four places to check

Raw screens only: no device frames or captions.

## Where they came from

- **Android:** the `nijii-pixel7` emulator (Pixel 7 size, 1080×2400 at 420 dpi, Android 16 / API
  36, x86_64), with the release build (`scripts/ferrotwin build android --release`,
  signed with the debug key, which doesn't change what's on screen). The status bar is in demo
  mode (`maestro/prepare-android.sh`); the checklist and readout shots show 1:07 there, so the
  clock agrees with the "search started" time on the readout. They were taken screen by screen
  with the flows below (`flows/shots/`), after `flows/seed.yaml`.
- **iOS:** an iPhone 17 Pro Max simulator (iOS 26.4, Xcode 27.2), with the Release build for the
  simulator (`scripts/ferrotwin build ios --release`), in one run of `flows/capture.yaml`. The
  status bar is overridden to 9:41, full battery and signal.

Release builds have no test seams, so the countdown in `03` and `04` is real time, a minute or so
into the search. Nothing debug-only is on screen.

## Regenerating

Graphics (Python 3 with Pillow, and the Noto Sans fonts at `/usr/share/fonts/truetype/noto/`):

```sh
python3 store/scripts/graphics.py    # graphics/play-icon-512.png, graphics/feature-graphic-1024x500.png
python3 store/scripts/portrait.py    # source/margaret.jpg
```

Screenshots: install a release build on a fresh light-mode device, then run `flows/capture.yaml`,
which clears the app's data, onboards, seeds everything (`flows/seed.yaml`) and takes the eight
screenshots in Maestro's output folder:

```sh
# Android, from the repository's root: one emulator (it's prepared: demo mode, system keyboard)
scripts/emulator.sh up 5580
scripts/heavy.sh app/scripts/ferrotwin build android --abis x86_64 --release
adb -s emulator-5580 install -r app/target/ferrotwin/nijii/android/app/build/outputs/apk/release/app-release.apk
maestro --device emulator-5580 test --test-output-dir /tmp/shots store/flows/capture.yaml
scripts/emulator.sh down 5580

# iOS, on the Mac, from the repository's root
app/scripts/ferrotwin build ios --release
xcrun simctl boot "iPhone 17 Pro Max" && xcrun simctl ui "iPhone 17 Pro Max" appearance light
xcrun simctl status_bar "iPhone 17 Pro Max" override --time 9:41 --dataNetwork wifi --wifiBars 3 \
  --cellularMode active --cellularBars 4 --batteryState charged --batteryLevel 100
xcrun simctl install "iPhone 17 Pro Max" ~/Library/Developer/Xcode/DerivedData/Nijii-*/Build/Products/Release-iphonesimulator/Nijii.app
maestro --device <its udid> test --test-output-dir /tmp/shots store/flows/capture.yaml
```

The PNGs land in `/tmp/shots/<run>/capture/takeScreenshot/`. Play wants them without an alpha
channel (Android's screencap has one): convert them to RGB before committing.

Release builds on Android ask about exact alarms when Home comes back from the profile;
`flows/seed-profile.yaml` answers "Not Now". The flows select by testID (`spec/testids.json`) and
reuse `maestro/subflows/`, so they run on both platforms. On iOS, Maestro counts a field under
the screen's header as visible and a tap there misses it, so `flows/field.yaml` and
`flows/seed-profile.yaml` drag the page before tapping.

## Play's foreground-service video

Play asks for a video of the `specialUse` foreground service (the search's countdown,
`app/ferrotwin.toml` `[notifications] ongoing-reason`). It isn't kept in the repository. It was
recorded on the same emulator with a debug build (for the `backtosafety://debug/clock` seam), about
100 seconds:

1. Home → Start Emergency Search: the countdown starts at 15:00.
2. The clock is moved forward about nine and a half minutes (`backtosafety://debug/clock?advance=560`),
   so the five-minute warning comes within a minute instead of ten, and Home shows the search
   still running.
3. The screen is locked: the lock screen shows "Emergency In Progress" with its countdown, then
   the "Under 5 Minutes Left" warning arrives there.
4. Unlock, open the search, acknowledge the warning, Found — Safe: the countdown goes away.

The ongoing countdown is a silent notification, and Android hides silent notifications from the
lock screen by default; the recording turned on Settings → Notifications → "Show silent
notifications" on the lock screen, and allowed exact alarms for the app.
