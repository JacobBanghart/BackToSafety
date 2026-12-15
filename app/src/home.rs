//! Home (at d494e28, the native app's android/app/.../home/HomeScreen.kt): who's cared for, the emergency button, contacts
//! and places, the emergency info card, settings.

use nijii_core::readiness::{readiness_checklist, ReadinessItem};
use nijii_core::store::{ContactEntity, Result as StoreResult};
use nijii_core::Profile;
use serde_json::json;

use crate::analytics::{self, Event};
use crate::store;
use ferrotwin::t;

/// Set once the user has answered the dialog about exact alarms, either way.
const EXACT_ALARMS_ASKED: &str = "exact_alarms_asked";

ferrotwin::screen! {
    pub struct Home {
        name: String,
        has_profile: bool,
        photo: String,
        /// The counts on the Contacts and Places tiles; None until read, and when a read failed.
        contacts: Option<i32>,
        places: Option<i32>,
        emergency: bool,
        seconds_left: i32,
        started_ms: i64,
        checked: i32,
        info: Vec<InfoItem>,
        /// The readiness card's lines: empty unless the profile, contacts and places were all read.
        readiness: Vec<ReadinessLine>,
        asking_exact_alarms: bool,
        /// Times Home has come to the top in this process.
        entries: i32,
    }

    /// One line of the emergency info card.
    pub struct InfoItem {
        pub label: String,
        pub value: String,
    }

    /// One line of the readiness card ("Recent photo", "Add").
    pub struct ReadinessLine {
        pub label: String,
        pub state: String,
        pub done: bool,
        pub item: String,
    }

    impl Home {
        /// Each time Home comes to the top (nijii's mount effect, RN's useFocusEffect); not when
        /// the app comes back to the foreground.
        fn appeared(&mut self) {
            self.entries += 1;
            ask_for_notifications();
            let store = store();
            // The running search first: nothing optional (the profile, the counts) may delay or
            // fail the button's state.
            let active = store.active_emergency().ok().flatten();
            self.emergency = active.is_some();
            // Back after a crash: the process couldn't start the countdown from the background.
            if let Some(active) = &active {
                crate::emergency::show_countdown(active);
            }
            self.started_ms = active.as_ref().and_then(|a| a.started_at_ms()).unwrap_or(0);
            self.checked = active.map_or(0, |a| a.checked_steps.len() as i32);
            self.tick();
            let profile = store.profile();
            let contacts = store.contacts();
            let places = store.destinations().map(|d| d.len());
            drop(store);
            self.contacts = contacts.as_ref().ok().map(|c| c.len() as i32);
            self.places = places.as_ref().ok().map(|n| *n as i32);
            self.readiness = readiness(&profile, &contacts, &places);
            let profile = profile.ok().flatten();
            self.has_profile = profile.as_ref().is_some_and(|p| !p.name.is_empty());
            self.name = profile.as_ref().map(|p| p.name.clone()).unwrap_or_default();
            self.photo = profile.as_ref().and_then(|p| p.photo_uri.clone()).unwrap_or_default();
            self.info = profile
                .map(|p| {
                    [
                        (t!("home:emergencyInfo.healthNotes"), p.medical_conditions),
                        (t!("home:emergencyInfo.medications"), p.medications),
                        (t!("home:emergencyInfo.cognitiveStatus"), p.cognitive_status),
                        (t!("home:emergencyInfo.deescalation"), p.deescalation_techniques),
                    ]
                    .into_iter()
                    .filter_map(|(label, value)| {
                        value.filter(|v| !v.is_empty()).map(|value| InfoItem { label, value })
                    })
                    .collect()
                })
                .unwrap_or_default();
            self.check_exact_alarms();
        }

        /// Whether to say why alerts can come late. Also on each resume: back from the system's
        /// page without entering Home.
        fn check_exact_alarms(&mut self) {
            self.asking_exact_alarms = !ferrotwin::platform::debuggable() && should_ask_for_exact_alarms(self.back_on_home());
        }
        /// Whether Home is back from another screen: not the first Home of the process, which is
        /// what opening the app shows, where the dialog could take a frightened user's first tap.
        pub(crate) fn back_on_home(&self) -> bool {
            self.entries > 1
        }
        fn allow_exact_alarms(&mut self) {
            self.exact_alarms_answered();
            ferrotwin_notifications::open_exact_alarm_settings();
        }
        fn exact_alarms_answered(&mut self) {
            self.asking_exact_alarms = false;
            let _ = store().put_setting(EXACT_ALARMS_ASKED, "true");
        }

        /// Every second: the running search's countdown.
        fn tick(&mut self) {
            if self.emergency {
                let now = nijii_core::clock::AppClock::now_ms();
                self.seconds_left = nijii_core::emergency::seconds_remaining(self.started_ms, now) as i32;
            }
        }

        fn title(&self) -> String {
            if self.has_profile { self.name.clone() } else { t!("home:appTitle") }
        }

        fn expired(&self) -> bool {
            self.emergency && self.seconds_left == 0
        }

        /// A search with time left: the button shows the countdown as its headline.
        fn running(&self) -> bool {
            self.emergency && !self.expired()
        }

        /// How much of the search window has run out (0 to 1): the brighter red sweeps across
        /// the button with it.
        fn sweep(&self) -> f64 {
            if !self.running() {
                return 0.0;
            }
            let window = nijii_core::emergency::SEARCH_WINDOW_SECONDS as f64;
            (window - f64::from(self.seconds_left)) / window
        }

        fn button_title(&self) -> String {
            match (self.emergency, self.expired()) {
                (false, _) => t!("home:emergencyButton.startTitle"),
                (true, true) => t!("home:emergencyButton.timerExpiredTitle"),
                (true, false) => t!("home:emergencyButton.activeTitle"),
            }
        }

        fn button_subtitle(&self) -> String {
            match (self.emergency, self.expired()) {
                (false, _) => t!("home:emergencyButton.startSubtitle"),
                (true, true) => t!("home:emergencyButton.timerExpiredSubtitle"),
                (true, false) => t!("home:emergencyButton.remaining", time = self.countdown(), checked = self.checked, total = nijii_core::emergency::STEP_IDS.len()),
            }
        }

        fn countdown(&self) -> String {
            nijii_core::emergency::format_countdown(i64::from(self.seconds_left))
        }

        fn steps_done(&self) -> String {
            t!("home:emergencyButton.stepsDone", checked = self.checked, total = nijii_core::emergency::STEP_IDS.len())
        }

        fn contacts_subtitle(&self) -> String {
            contacts_subtitle(self.contacts)
        }

        fn places_subtitle(&self) -> String {
            places_subtitle(self.places)
        }

        fn readiness_summary(&self) -> String {
            let done = self.readiness.iter().filter(|l| l.done).count();
            t!("home:readiness.summary", done = done, total = self.readiness.len())
        }

        fn open_contacts(&mut self) {
            analytics::screen_viewed("contacts", "home");
            ferrotwin::navigation::push(crate::contacts::Contacts::ROUTE);
        }

        fn open_settings(&mut self) {
            analytics::screen_viewed("settings", "home");
            ferrotwin::navigation::push(crate::settings::Settings::ROUTE);
        }

        fn open_profile(&mut self) {
            analytics::screen_viewed("profile", "home");
            ferrotwin::navigation::push(crate::profile::Profile::ROUTE);
        }
        fn open_emergency(&mut self) {
            ferrotwin::navigation::push(crate::emergency::Emergency::ROUTE);
        }
        fn open_places(&mut self) {
            analytics::track(Event::DestinationAddTapped, json!({ "source": "home" }));
            ferrotwin::navigation::push(crate::destinations::Places::ROUTE);
        }
        fn open_readout(&mut self) {
            analytics::screen_viewed("readout", "home");
            ferrotwin::navigation::push(crate::readout::Readout::ROUTE);
        }
        /// A readiness line opens the screen that fills it in, as its home shortcut does.
        fn open_readiness(&mut self, index: u32) {
            let Some(line) = self.readiness.get(index as usize) else { return };
            match line.item.as_str() {
                "contacts" => self.open_contacts(),
                "places" => self.open_places(),
                _ => self.open_profile(),
            }
        }
    }

    // A quick action: a 44 disc with its icon, the title, a 14 count under it; lg inside the
    // card's 1 dp border (17 here, drawn inside).
    component QuickAction(symbol, heading, detail, tap, tag) {
        Card(action: tap, id: tag, padding: 17, gap: xs, align: center, fill: true) {
            Icon(symbol, size: 22, color: primary_text, decorative: true, frame: 44, radius: round,
                 background: icon_container, margin_bottom: xs)
            Text(heading, style: body_bold, color: text)
            // 14, not caption: the counts are read at a glance by older eyes.
            Text(detail, style: label, weight: regular, tracking: 0, color: text_secondary)
        }
    }

    // The emergency button: idle (or out of time) a title and a subtitle by a warning disc;
    // running, "EMERGENCY IN PROGRESS", the countdown as its headline and the steps done. The
    // brighter red sweeps across it as the window runs out. Read as one ("title, subtitle"), as
    // nijii's.
    component EmergencyButton(tone) {
        Card(action: open_emergency, id: "home-start-emergency", label: format!("{}, {}", self.button_title(), self.button_subtitle()),
             radius: radius_lg, background: tone, progress: sweep, progress_color: emergency_sweep, shadow: 4,
             padding_x: xl, padding_y: lg) {
            if running {
                Row(gap: 0) {
                    Column(gap: xxs, fill: true) {
                        Row(gap: xs) {
                            Icon("clock.fill", size: 18, color: on_status, decorative: true)
                            Text(t("home:emergencyButton.activeTitle"), style: label, tracking: 1, upper: true, color: on_status)
                        }
                        Row(gap: sm) {
                            // Display size, and it doesn't grow with the text size: at large text it
                            // broke "left" mid-word.
                            Text(countdown, style: countdown_small, color: on_status)
                            Text(t("home:emergencyButton.timeLeft"), style: title, color: on_status)
                        }
                        Text(steps_done, style: body, weight: medium, color: on_status)
                    }
                    Icon("chevron.right", size: 24, color: on_status, decorative: true)
                }
            } else {
                Row(gap: md) {
                    Icon("exclamationmark.triangle.fill", look: [card, on_status_circle], size: 28, color: on_status,
                         decorative: true)
                    Column(gap: 2, fill: true) {
                        Text(button_title, style: body_bold, color: on_status)
                        // 14 at least, in full white: older eyes read it in sun, white on red.
                        Text(button_subtitle, style: label, weight: medium, tracking: 0, color: on_status)
                    }
                    Icon("chevron.right", size: 20, color: on_status_faint, decorative: true)
                }
            }
        }
    }

    view(on_enter: appeared, on_resume: check_exact_alarms, every_second: tick) {
        // Sections spaced by explicit gaps (xl under the header, lg under the rest), as nijii.
        Scroll(gap: 0, padding: lg, background: background, padding_top: 20, padding_bottom: xxl) {
            Row(gap: md, margin_bottom: xl) {
                Column(gap: xxs, fill: true) {
                    if has_profile {
                        Text(t("home:caringFor"), style: caption, color: text_secondary, weight: semibold, upper: true,
                             tracking: 0.8)
                    }
                    Text(title, style: headline, color: text, lines: 1)
                }
                // One button, the pencil too, read as "Edit profile": a `label:` here would take
                // `home-photo` out of the tree, so the picture carries it.
                Box(action: open_profile, id: "home-profile", align: bottom_end) {
                    if !photo.is_empty() {
                        Photo(photo, size: 56, shape: circle, id: "home-photo", label: t("home:editProfile"))
                    }
                    if photo.is_empty() {
                        Icon("person.fill", size: 28, color: text_secondary, label: t("home:editProfile"), frame: 56,
                             radius: round, background: primary_light, border: border)
                    }
                    Icon("pencil", size: 10, color: on_primary, decorative: true, frame: 20, radius: round,
                         background: primary, border: background, border_width: 2)
                }
            }
            EmergencyButton(tone: if emergency { emergency_active } else { emergency_idle }, margin_bottom: lg)
            Row(gap: md, margin_bottom: lg) {
                QuickAction(symbol: "phone.fill", heading: t("home:quickActions.contacts"), detail: contacts_subtitle,
                            tap: open_contacts, tag: "home-contacts",
                            label: format!("{}, {}", t!("home:quickActions.contacts"), self.contacts_subtitle()))
                QuickAction(symbol: "mappin.and.ellipse", heading: t("home:quickActions.places"), detail: places_subtitle,
                            tap: open_places, tag: "home-places",
                            label: format!("{}, {}", t!("home:quickActions.places"), self.places_subtitle()))
            }
            if has_profile {
                // One set with the tiles above: the same disc, a bold title and a second line, as
                // a row because the card is full width. The chevron says the whole card opens it.
                Card(action: open_readout, id: "home-readout", padding: 17, gap: 0, margin_bottom: lg) {
                    Row(gap: md) {
                        Icon("note.text", size: 22, color: primary_text, decorative: true, frame: 44, radius: round,
                             background: icon_container)
                        Column(gap: xxs, fill: true) {
                            Text(t("home:emergencyInfo.title"), style: body_bold, color: text, lines: 1)
                            Text(t("home:emergencyInfo.script911"), style: caption, weight: semibold, color: primary_text)
                        }
                        Icon("chevron.right", size: 20, color: primary_text, decorative: true)
                    }
                    if !info.is_empty() {
                        Divider(color: border, margin_top: md)
                        Column(gap: md, padding_top: md) {
                            for item in info {
                                Column(gap: xxs) {
                                    Text(item.label, style: small, color: text_secondary, weight: bold, upper: true,
                                         tracking: 0.6)
                                    Text(item.value, color: text, lines: 2)
                                }
                            }
                        }
                    }
                }
            }
            if !readiness.is_empty() {
                // What's filled in for the script and the search, each line opening the screen
                // that fills it in. Done is said by the icon and the word, not by color alone.
                Card(padding_x: 1, padding_y: 9, gap: 0, margin_bottom: lg) {
                    // Title and tally read as one heading, as in the native apps.
                    Row(gap: sm, padding_x: lg, padding_y: sm, heading: true) {
                        Text(t("home:readiness.title"), style: body_bold, color: text, fill: true)
                        Text(readiness_summary, style: label, weight: medium, tracking: 0, color: text_secondary)
                    }
                    for line, index in readiness {
                        // 48 tall at least, the whole line the button.
                        Row(gap: md, action: open_readiness(index), label: format!("{}, {}", line.label, line.state),
                            padding_x: lg, padding_y: if line.done { md } else { sm }) {
                            // To do: a plus in a circle (an empty circle read as a radio button).
                            Icon(if line.done { "checkmark.circle.fill" } else { "plus" }, size: if line.done { 22 } else { 14 },
                                 color: if line.done { success_text } else { primary_text }, decorative: true,
                                 frame: if line.done { 22 } else { 20 }, radius: round,
                                 border: if line.done { clear } else { primary_text },
                                 border_width: if line.done { 0 } else { 1.5 }, margin: if line.done { 0 } else { 1 })
                            Text(line.label, color: text, fill: true)
                            if line.done {
                                Text(line.state, style: label, tracking: 0, color: text_secondary)
                                Icon("chevron.right", size: 16, color: text_secondary, decorative: true)
                            } else {
                                // A tonal capsule at body size: a button, quieter than the red one.
                                Row(gap: 0, height: 36, radius: round, background: primary_light, padding_x: lg) {
                                    Text(line.state, style: body_bold, color: primary_text)
                                }
                            }
                        }
                    }
                }
            }
            // A plain row, not a card: used rarely, it doesn't carry the cards' weight.
            Row(gap: sm, action: open_settings, id: "home-settings", radius: radius_lg, padding_x: lg, padding_y: md,
                margin_bottom: sm) {
                Icon("gearshape", size: 18, color: text_secondary, decorative: true)
                Text(t("home:settingsLink"), color: text_secondary, fill: true)
                Icon("chevron.right", size: 16, color: text_secondary, decorative: true)
            }
            // Over the emergency button, so a tap outside answers it too, unlike the dialogs of
            // a running search: someone in a hurry is one tap from starting.
            Modal(look: dialog, shown: asking_exact_alarms, on_dismiss: exact_alarms_answered, dismiss_outside: true) {
                Card(look: dialog_card) {
                    Text(t("settings:sections.alerts.title"), look: dialog_title)
                    Text(t("settings:sections.alerts.description"), look: dialog_message)
                    Row(gap: md, fill: true) {
                        Row(look: [card, dialog_button], gap: 0, justify: center, action: exact_alarms_answered,
                            id: "home-alarms-not-now", background: clear, border: border) {
                            Text(t("common:notNow"), style: body_bold, color: text, align: center)
                        }
                        Row(look: [card, dialog_button], gap: 0, justify: center, action: allow_exact_alarms,
                            id: "home-alarms-allow", background: primary) {
                            Text(t("common:openSettings"), style: body_bold, color: on_primary, align: center)
                        }
                    }
                }
            }
        }
    }
}

/// The Contacts tile's count. Until it's read, or when the read failed, the plain subtitle rather
/// than "None added", which would tell the user to add what they may already have.
fn contacts_subtitle(count: Option<i32>) -> String {
    match count {
        None => t!("home:quickActions.contactsSubtitle"),
        Some(0) => t!("home:quickActions.contactsNone"),
        Some(n) => t!("home:quickActions.contactsSaved", count = n),
    }
}

/// The Places tile's count, as Contacts': "Likely spots" with none saved contradicted the
/// readiness card's "Likely places: Add".
fn places_subtitle(count: Option<i32>) -> String {
    match count {
        None => t!("home:quickActions.placesSubtitle"),
        Some(0) => t!("home:quickActions.placesNone"),
        Some(n) => t!("home:quickActions.placesSaved", count = n),
    }
}

/// The readiness card's lines (nijii-core's checklist), or none unless all three reads worked: a
/// failed read must not tell the user to add what they already have.
fn readiness(
    profile: &StoreResult<Option<Profile>>,
    contacts: &StoreResult<Vec<ContactEntity>>,
    places: &StoreResult<usize>,
) -> Vec<ReadinessLine> {
    let (Ok(profile), Ok(contacts), Ok(places)) = (profile, contacts, places) else { return Vec::new() };
    let alert_circle = contacts.iter().filter(|c| c.notify_on_emergency).count();
    readiness_checklist(profile.as_ref(), contacts.len(), alert_circle, *places)
        .into_iter()
        .map(|check| ReadinessLine {
            label: ferrotwin::i18n::format(&format!("home:readiness.items.{}", check.label_key), &[]),
            state: ferrotwin::i18n::format(&format!("home:readiness.{}", check.action_key), &[]),
            done: check.done,
            item: match check.item {
                ReadinessItem::Photo => "photo",
                ReadinessItem::Description => "description",
                ReadinessItem::Contacts => "contacts",
                ReadinessItem::Places => "places",
            }
            .into(),
        })
        .collect()
}

/// Whether Home's dialog about exact alarms has something to say: Home is back from another screen
/// (`back_on_home`), they're off, onboarding is done, no search is running, and it hasn't been
/// answered. Not until notifications are allowed: there's no alert to be late before that, and the
/// system's dialog is what's on screen. Debuggable builds
/// never get as far (`check_exact_alarms`), for the reason [`ask_for_notifications`] gives: Maestro
/// grants notifications and exact alarms start off, so it would sit over every flow.
pub(crate) fn should_ask_for_exact_alarms(back_on_home: bool) -> bool {
    let store = store();
    back_on_home
        && ferrotwin_notifications::exact_alarms() == Some(false)
        && ferrotwin_notifications::enabled()
        && store.is_onboarded().unwrap_or(false)
        && store.active_emergency().ok().flatten().is_none()
        && store.setting(EXACT_ALARMS_ASKED).ok().flatten().is_none()
}

/// Notifications for the countdown alerts: asked for once, on Home after onboarding (Android 13
/// up; iOS), as App.kt does. Not in debuggable builds, nijii's test builds, where the system's
/// dialog would sit over the flows.
fn ask_for_notifications() {
    if ferrotwin::platform::debuggable() || !crate::away().should_ask_for_notifications().unwrap_or(false) {
        return;
    }
    // on_enter: the system's dialog closing doesn't bring Home back in, so this asks once.
    ferrotwin_notifications::request_permission(|granted| {
        let _ = crate::away().notifications_answered(granted);
    });
}

#[cfg(test)]
mod tests {
    use nijii_core::store::{ContactEntity, StoreError};
    use nijii_core::Profile;

    use super::{contacts_subtitle, places_subtitle, readiness};

    fn catalog() {
        ferrotwin::i18n::install(crate::CATALOG);
    }

    fn failed() -> StoreError {
        StoreError::Closed
    }

    /// The readiness card shows only when the profile, contacts and places were all read: a
    /// failed read is not "nothing added".
    #[test]
    fn readiness_shows_only_when_every_read_worked() {
        catalog();
        let profile = Profile { name: "Margaret Smith".into(), ..Default::default() };
        let contact = ContactEntity { name: "John".into(), phone: "5551234567".into(), notify_on_emergency: true, ..Default::default() };
        let lines = readiness(&Ok(Some(profile.clone())), &Ok(vec![contact.clone()]), &Ok(0));
        let shown: Vec<_> = lines.iter().map(|l| (l.label.as_str(), l.state.as_str(), l.done)).collect();
        assert_eq!(
            shown,
            [("Recent photo", "Add", false), ("Physical description", "Add", false), ("Emergency contacts", "Done", true), ("Likely places", "Add", false)]
        );
        assert!(readiness(&Err(failed()), &Ok(vec![contact.clone()]), &Ok(0)).is_empty(), "the profile's read failed");
        assert!(readiness(&Ok(Some(profile.clone())), &Err(failed()), &Ok(0)).is_empty(), "the contacts' read failed");
        assert!(readiness(&Ok(Some(profile)), &Ok(vec![contact]), &Err(failed())).is_empty(), "the places' read failed");
    }

    /// Contacts saved but none gets the emergency texts: "No one in Alert Circle", "Turn on".
    #[test]
    fn readiness_asks_to_turn_on_the_alert_circle() {
        catalog();
        let contact = ContactEntity { name: "John".into(), phone: "5551234567".into(), notify_on_emergency: false, ..Default::default() };
        let lines = readiness(&Ok(None), &Ok(vec![contact]), &Ok(2));
        assert_eq!((lines[2].label.as_str(), lines[2].state.as_str(), lines[2].item.as_str()), ("No one in Alert Circle", "Turn on", "contacts"));
        assert!(lines[3].done, "two places");
    }

    /// The tiles' counts, and the plain subtitle when the count couldn't be read.
    #[test]
    fn the_tiles_count_what_was_read() {
        catalog();
        assert_eq!(places_subtitle(Some(0)), "None added");
        assert_eq!(places_subtitle(Some(2)), "2 saved");
        assert_eq!(places_subtitle(None), "Likely spots");
        assert_eq!(contacts_subtitle(Some(1)), "1 saved");
        assert_eq!(contacts_subtitle(None), "People to call");
    }
}
