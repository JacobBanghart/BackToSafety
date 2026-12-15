# Checking nijii's exact-alarm prompt

Moved from ferrotwin's docs/building-nijii.md (ferrotwin f247720) when nijii left the ferrotwin repo. Run commands from `app/`, with `scripts/ferrotwin` in place of the ferrotwin CLI.

From Android 14 exact alarms start off, so nijii asks, in two places. Settings has a card
(`settings-allow-alarms`) while `ferrotwin_notifications::exact_alarms()` is `Some(false)`, re-read on
each resume, so coming back from the system's page is enough. Home has a one-time dialog
(`home-alarms-allow`, `home-alarms-not-now`), remembered in the `exact_alarms_asked` setting after
either answer; a tap outside and Back answer it too, so it's one tap from the emergency button. It
waits for onboarding and for notifications to be allowed, and never shows during a search. Nor on
the Home that opening the app shows, resumed or not: only once Home is back from another screen in
the same process, so it can't take the first tap of someone opening the app to start a search.

Debuggable builds leave the dialog out, as they leave out the notifications prompt. Maestro's
`launchApp` grants notifications, and exact alarms are off on API 36, so it would sit over all 14
flows. Neither the flows nor `scripts/ui-diff` cover it, so check it on a release build
(`ferrotwin build android --app examples/nijii --abis x86_64 --release`), turning the setting with
`adb shell cmd appops set --uid com.backtosafety.app SCHEDULE_EXACT_ALARM allow` (`default` takes it
back, and stops the process). With it at `default`, onboarded, notifications allowed and the dialog
unanswered (`pm clear` starts over): a cold start shows Home with no dialog, and back on Home from
