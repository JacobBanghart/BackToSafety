//! The emergency search (at d494e28, the native app's android/app/.../emergency/EmergencyScreen.kt): the 15-minute
//! countdown, what they're wearing, the actions (found, call 911, the info sheet, alert the
//! circle), the search protocol and the tips. nijii-core decides everything (the steps, the
//! countdown, its alerts, the alert text, alerts while away); the screen shows it, and the
//! phone vibrates with each alert. An ongoing notification runs with the search, as the
//! hand-written app's CountdownService does: it's what keeps alerts on time with the phone
//! locked, where exact alarms are off, as they are by default from Android 14.

use nijii_core::clock::AppClock;
use nijii_core::emergency::{self, ActiveEmergency, CountdownAlert};
use ferrotwin_haptics::Haptic;
use serde_json::json;

use nijii_core::alerts::{alerts_to_schedule, emergency_911_called_properties, emergency_ended_properties, sms_result_properties, DialTarget, SmsResult};
use nijii_core::alerts::ScheduledAlert;
use nijii_core::analytics::Analytics;
use nijii_core::emergency_away::AlertScheduler;
use nijii_core::store::StoreError;

use crate::analytics::{self, Event};
use crate::{away, local_time, store, translator};
use ferrotwin::t;

const SEARCH_WINDOW_SECONDS: i64 = 15 * 60;
/// The running search's own channel: silent, unlike the alerts'. The hand-written app's id
/// (CountdownService.CHANNEL_ID), so a phone updated from it keeps one channel, with what the
/// user set on it, rather than gaining a second (docs/upgrade-android.md).
pub(crate) const ONGOING_CHANNEL: &str = "emergency_ongoing";

/// Which of nijii's modals shows (its `Modal` enum); none when empty.
const FOUND: &str = "found";
const LEAVE: &str = "leave";
const CATCH_UP_WARNING: &str = "catchup-warning";
const CATCH_UP_EXPIRED: &str = "catchup-expired";
const NO_CONTACTS: &str = "no-contacts";
const SMS_ERROR: &str = "sms-error";

ferrotwin::screen! {
    pub struct Emergency {
        active: Option<ActiveEmergency>,
        steps: Vec<Step>,
        wearing: String,
        show_wearing: bool,
        seconds_left: i32,
        name: Option<String>,
        techniques: Option<String>,
        dominant_hand: Option<String>,
        places: Vec<String>,
        modal: String,
        /// A failed save was reported, until one works: not once per keystroke.
        save_failing: bool,
        /// Reading the saved emergency failed (not: there is none), so none was started or
        /// shown: the screen says so, with Retry (57e88e5).
        load_failed: bool,
        /// Notifications can't be posted, so the Leave dialog says the alerts won't come.
        notifications_off: bool,
    }

    /// A checklist row, with what it shows and its test ID.
    pub struct Step {
        pub id: String,
        pub number: String,
        pub title: String,
        pub description: String,
        pub hint: String,
        pub checked: bool,
        /// What screen readers say of `checked`: "Done" or "Not done".
        pub state: String,
        pub urgent: bool,
        pub places: String,
    }

    impl Emergency {
        /// On the screen (nijii's mount effect): the running emergency, or a new one. The
        /// emergency is read first and alone: the profile and places only add to the screen.
        fn entered(&mut self) {
            let store = store();
            let saved = match store.active_emergency() {
                Ok(saved) => saved,
                // A failed read is not "no emergency": starting one would replace the running
                // one (its start, its incident, its countdown). The search this screen already
                // holds is still the one running; otherwise it says so and offers Retry.
                Err(e) => {
                    analytics::save_failed("emergency", "load", &e);
                    if self.active.is_none() {
                        self.load_failed = true;
                        return;
                    }
                    self.active.clone()
                }
            };
            self.load_failed = false;
            let active = match saved {
                Some(saved) => saved,
                None => {
                    analytics::event(Event::EmergencyStarted);
                    let started_at = iso(AppClock::now_ms());
                    let incident_id = store.create_incident(&started_at).ok();
                    let new = ActiveEmergency { started_at, wearing: String::new(), checked_steps: Vec::new(), incident_id };
                    if let Err(e) = store.save_active_emergency(&new) {
                        self.save_failed(&e);
                    }
                    ferrotwin_haptics::play(Haptic::Warning);
                    new
                }
            };
            let profile = store.profile().ok().flatten();
            self.name = profile.as_ref().map(|p| p.name.clone());
            self.techniques = profile.as_ref().and_then(|p| p.deescalation_techniques.clone()).filter(|t| !t.is_empty());
            self.dominant_hand = profile.and_then(|p| p.dominant_hand);
            self.places = store.destinations().unwrap_or_default().into_iter().map(|d| d.name).collect();
            show_countdown(&active);
            self.wearing = active.wearing.clone();
            let loaded = self.steps.is_empty() || self.active.as_ref().map(|a| &a.started_at) != Some(&active.started_at);
            if loaded {
                self.show_wearing = true;
                self.modal.clear();
            }
            self.active = Some(active);
            self.rebuild_steps();
            // Opened on a search whose time is already up.
            if loaded && self.remaining(AppClock::now_ms()) <= 0 {
                ferrotwin_haptics::play(Haptic::Error);
            }
        }

        /// Retry, after the saved emergency couldn't be read: the read again, then the
        /// screen's start, as opening it does.
        fn retry(&mut self) {
            self.entered();
            if !self.load_failed {
                self.shown();
            }
        }

        /// Showing (nijii's ON_START: entered, or back from another screen or app): the
        /// countdown picks up from now, and an alert that came due while away is caught up.
        fn shown(&mut self) {
            self.check_notifications();
            // Nothing loaded: catching up would cancel the running search's scheduled alerts,
            // and the store can't say what to arm again.
            if self.load_failed {
                return;
            }
            let now = AppClock::now_ms();
            self.seconds_left = self.remaining(now) as i32;
            if let Ok(Some(alert)) = away().shown(now) {
                buzz(alert);
                self.modal = match alert {
                    CountdownAlert::Warning => CATCH_UP_WARNING,
                    CountdownAlert::Expired => CATCH_UP_EXPIRED,
                }
                .into();
            }
        }

        /// Not showing (another screen on top, the app in the background): the countdown's
        /// alerts become notifications. EmergencyAway arms from what's saved, so what didn't save
        /// gets another try; if the store still can't help, they go out from what's here.
        fn left(&mut self) {
            if self.load_failed {
                return;
            }
            let now = AppClock::now_ms();
            if !self.save() || away().left(now).is_err() {
                if let Some(started) = self.active.as_ref().and_then(|a| a.started_at_ms()) {
                    crate::Notifier.schedule(alerts_to_schedule(started, now));
                }
            }
        }

        /// Every second on the screen: the countdown, re-derived from the start (alerts fire on
        /// crossing a mark).
        fn tick(&mut self) {
            // Over, under the found dialog: nothing more comes due.
            if self.active.is_none() {
                return;
            }
            let now = AppClock::now_ms();
            let next = self.remaining(now);
            let prev = i64::from(self.seconds_left);
            for alert in away().in_app_alerts(prev, next, now) {
                buzz(alert);
            }
            self.seconds_left = next as i32;
        }

        fn remaining(&self, now: i64) -> i64 {
            // Over: the countdown stays where it stopped.
            let Some(active) = &self.active else { return i64::from(self.seconds_left) };
            active.started_at_ms().map_or(SEARCH_WINDOW_SECONDS, |s| emergency::seconds_remaining(s, now))
        }

        fn rebuild_steps(&mut self) {
            let checked = self.active.as_ref().map(|a| a.checked_steps.clone()).unwrap_or_default();
            let number = t!("common:emergencyNumber");
            let places = {
                let shown: Vec<&str> = self.places.iter().take(5).map(String::as_str).collect();
                let more = self.places.len().saturating_sub(5);
                shown.join(" • ") + &if more > 0 { format!(" +{more}") } else { String::new() }
            };
            self.steps = emergency::build_initial_steps(&translator("emergency"), &number)
                .into_iter()
                .map(|s| {
                    let done = checked.contains(&s.id);
                    Step {
                        number: s.step.to_string(),
                        hint: s.hint.unwrap_or_default(),
                        places: places.clone(),
                        checked: done,
                        state: if done { t!("emergency:checklist.done") } else { t!("emergency:checklist.notDone") },
                        urgent: s.urgent,
                        title: s.title,
                        description: s.description,
                        id: s.id,
                    }
                })
                .collect();
        }

        /// Whether the running search is saved (a search that's over has nothing to save).
        fn save(&mut self) -> bool {
            let Some(active) = self.active.as_mut() else { return true };
            active.wearing = self.wearing.clone();
            active.checked_steps = self.steps.iter().filter(|s| s.checked).map(|s| s.id.clone()).collect();
            match store().save_active_emergency(active) {
                Ok(()) => {
                    self.save_failing = false;
                    true
                }
                Err(e) => {
                    self.save_failed(&e);
                    false
                }
            }
        }

        /// A search that isn't saved won't survive a restart: the caregiver has to know.
        fn save_failed(&mut self, error: &StoreError) {
            analytics::save_failed("emergency", "save", error);
            if !self.save_failing {
                self.save_failing = true;
                ferrotwin::dialog::alert(&t!("common:error"), &t!("common:saveFailed"), &t!("common:ok"));
            }
        }

        fn toggle(&mut self, index: u32) {
            // A tap on the way out: a save here would bring back a search that's over.
            if self.active.is_none() {
                return;
            }
            let Some(id) = self.steps.get(index as usize).map(|s| s.id.clone()) else { return };
            // Felt as well as seen, as in the native apps.
            ferrotwin_haptics::play(Haptic::Tap);
            if let Some(active) = self.active.as_mut() {
                if let Some(at) = active.checked_steps.iter().position(|c| *c == id) {
                    active.checked_steps.remove(at);
                } else {
                    analytics::track(Event::EmergencyStepCompleted, json!({ "step": id }));
                    active.checked_steps.push(id);
                }
            }
            self.rebuild_steps();
            self.save();
        }

        fn wearing_changed(&mut self) {
            self.save();
        }

        fn dismiss_wearing(&mut self) {
            self.show_wearing = false;
        }

        fn record(&mut self, outcome: Option<&str>, ended: bool) {
            let Some(active) = self.active.clone() else { return };
            let ended_at = ended.then(|| iso(AppClock::now_ms()));
            let checked: Vec<String> = self.steps.iter().filter(|s| s.checked).map(|s| s.id.clone()).collect();
            let id = store().record_incident(active.incident_id, &active.started_at, &checked, &self.wearing, outcome, ended_at.as_deref());
            if let (Ok(id), Some(a)) = (id, self.active.as_mut()) {
                a.incident_id = Some(id);
            }
        }

        /// emergency_completed's and emergency_cancelled's: how long, and how many steps done.
        fn ended_properties(&self) -> nijii_core::alerts::Properties {
            let started = self.active.as_ref().and_then(|a| a.started_at_ms()).unwrap_or_else(AppClock::now_ms);
            emergency_ended_properties(started, AppClock::now_ms(), self.steps.iter().filter(|s| s.checked).count())
        }

        fn found(&mut self) {
            // A second tap, or one on the way out.
            if self.active.is_none() {
                return;
            }
            Analytics::track(Event::EmergencyCompleted, self.ended_properties());
            self.record(Some("found"), true);
            self.finish();
            self.modal = FOUND.into();
        }

        /// Nothing of the search is left to come back: not saved, not armed, not on this screen.
        fn finish(&mut self) {
            if let Err(e) = store().clear_active_emergency() {
                self.save_failed(&e);
            }
            search_over();
            self.active = None;
        }

        /// Everything was deleted under the running search.
        pub(crate) fn forget(&mut self) {
            self.active = None;
        }

        fn call(&mut self) {
            // A tap on the way out.
            if self.active.is_none() {
                return;
            }
            ferrotwin_haptics::play(Haptic::Tap);
            // Only a call that was placed counts: a phone with no dialer (an iPad) says so and
            // records nothing as called (57e88e5).
            analytics::dial_then(&t!("common:emergencyNumber"), DialTarget::Emergency, "emergency", || {
                EmergencyModel::shared().update(|m| m.called());
            });
        }

        /// The dialer opened on the emergency number: 911 called, its step done and the
        /// incident's outcome.
        fn called(&mut self) {
            let Some(started) = self.active.as_ref().and_then(|a| a.started_at_ms()) else { return };
            Analytics::track(Event::Emergency_911_Called, emergency_911_called_properties(started, AppClock::now_ms(), self.steps_done()));
            // Calling marks the step done; a second call must not un-check it (nijii's F-17).
            if let Some(index) = self.steps.iter().position(|s| s.id == "call_911" && !s.checked) {
                self.toggle(index as u32);
            }
            self.record(Some("911_called"), false);
        }

        fn readout(&mut self) {
            analytics::screen_viewed("readout", "emergency");
            ferrotwin::navigation::push(crate::readout::Readout::ROUTE);
        }

        /// A text to the alert circle, through the phone's messages app.
        fn alert_circle(&mut self) {
            let phones: Vec<String> = store().emergency_contacts().unwrap_or_default().into_iter().map(|c| c.phone).collect();
            let recipients = nijii_core::phone::normalize_unique_sms_recipients(&phones);
            if recipients.is_empty() {
                self.modal = NO_CONTACTS.into();
                return;
            }
            let started = self.active.as_ref().and_then(|a| a.started_at_ms()).unwrap_or_else(AppClock::now_ms);
            let message = emergency::build_alert_sms(&translator("emergency"), self.name.as_deref(), &local_time(started), &self.wearing);
            let to: Vec<&str> = recipients.iter().map(String::as_str).collect();
            // iOS's message sheet says whether it went; Android's messages app doesn't.
            let count = to.len();
            ferrotwin_links::compose_text(&to, &message, move |result| {
                use ferrotwin_links::TextResult;
                let sms = match result {
                    TextResult::Sent => SmsResult::Sent,
                    TextResult::Cancelled => SmsResult::Cancelled,
                    TextResult::Failed => SmsResult::Failed,
                    TextResult::Unavailable => SmsResult::Unavailable,
                    TextResult::HandedOff => SmsResult::HandedOff,
                };
                if matches!(result, TextResult::Sent | TextResult::HandedOff) {
                    analytics::track(Event::EmergencyContactsAlerted, json!({ "recipient_count": count }));
                }
                Analytics::track(Event::EmergencySmsResult, sms_result_properties(sms, count));
                if matches!(result, TextResult::Unavailable | TextResult::Failed) {
                    EmergencyModel::shared().update(|e| e.modal = SMS_ERROR.into());
                }
            });
        }

        /// Back (the header's and the system's): ask first. With nothing loaded there's nothing
        /// to leave running.
        fn ask_to_leave(&mut self) {
            if self.load_failed {
                ferrotwin::navigation::back();
            } else if self.modal.is_empty() {
                self.check_notifications();
                self.modal = LEAVE.into();
            } else {
                self.dismiss();
            }
        }

        fn dismiss(&mut self) {
            let found = self.modal == FOUND;
            self.modal.clear();
            if found {
                ferrotwin::navigation::back();
            }
        }

        fn leave(&mut self) {
            // A second tap, on the way out.
            if self.modal != LEAVE {
                return;
            }
            analytics::event(Event::EmergencyLeave);
            self.modal.clear();
            ferrotwin::navigation::back();
        }

        fn end(&mut self) {
            if self.modal != LEAVE {
                return;
            }
            Analytics::track(Event::EmergencyCancelled, self.ended_properties());
            self.modal.clear();
            self.record(None, true);
            self.finish();
            ferrotwin::navigation::back();
        }

        /// Whether the countdown's alerts can't reach the phone while away. Not in debuggable
        /// builds, which never ask for the permission (as the hand-written app's test builds),
        /// so their screens match the goldens.
        fn check_notifications(&mut self) {
            self.notifications_off = !ferrotwin::platform::debuggable() && !ferrotwin_notifications::enabled();
        }

        /// The app's notification settings. Coming back shows the screen again, which checks
        /// them anew. Nothing to say if they can't open (the native apps say nothing either).
        fn notification_settings(&mut self) {
            ferrotwin_notifications::open_settings();
        }

        fn expired(&self) -> bool {
            self.seconds_left <= 0
        }

        fn timer_label(&self) -> String {
            if self.expired() {
                t!("emergency:timer.labelExpired")
            } else {
                t!("emergency:timer.labelActive")
            }
        }

        fn timer(&self) -> String {
            emergency::format_countdown(i64::from(self.seconds_left.max(0)))
        }

        fn timer_hint(&self) -> String {
            if self.expired() {
                t!("emergency:timer.hintExpired")
            } else {
                t!("emergency:timer.hintActive")
            }
        }

        fn steps_done(&self) -> usize {
            self.steps.iter().filter(|s| s.checked).count()
        }

        fn progress(&self) -> f64 {
            if self.steps.is_empty() { 0.0 } else { self.steps_done() as f64 / self.steps.len() as f64 }
        }

        fn direction(&self) -> Option<String> {
            emergency::direction_hint(&translator("emergency"), self.dominant_hand.as_deref())
        }

        fn tips(&self) -> String {
            match &self.techniques {
                Some(t) => format!("{}\n• {t}", t!("emergency:tips.body")),
                None => t!("emergency:tips.body"),
            }
        }

        fn catch_up_title(&self) -> String {
            if self.modal == CATCH_UP_EXPIRED { t!("emergency:alerts.expired.title") } else { t!("emergency:alerts.warning.title") }
        }

        fn catch_up_body(&self) -> String {
            if self.modal == CATCH_UP_EXPIRED { t!("emergency:alerts.expired.body") } else { t!("emergency:alerts.warning.body") }
        }

        fn info_title(&self) -> String {
            if self.modal == NO_CONTACTS { t!("emergency:modal.noContacts.title") } else { t!("emergency:modal.smsError.title") }
        }

        fn info_message(&self) -> String {
            if self.modal == NO_CONTACTS { t!("emergency:modal.noContacts.message") } else { t!("emergency:modal.smsError.message") }
        }
    }

    // A dialog (nijii's modal): heading and message over what it's given (its buttons); `top`
    // above the heading.
    component Dialog(shown, heading, message, top?) {
        Modal(look: dialog, shown: shown, on_dismiss: dismiss) {
            Card(look: dialog_card) {
                top
                Text(heading, look: dialog_title)
                Text(message, look: dialog_message)
                children
            }
        }
    }

    // A modal's full-width button.
    component ModalButton(words, tag, tone, tap) {
        Row(look: [card, dialog_button], gap: 0, justify: center, action: tap, id: tag, background: tone) {
            Text(words, style: body_bold)
        }
    }

    // The redesigned screen (0a4e791, spec/goldens/android/*/emergency-*.png): the countdown, then
    // Call 911 first and largest (the only red, so no warning icon by the title), Found second,
    // the readout and the circle, what they're wearing, the protocol and the tips.
    view(on_enter: entered, on_start: shown, on_stop: left, every_second: tick, on_back: ask_to_leave) {
        Column(background: background, id: "emergency-screen") {
            // ScreenHeader: back, then the title at the start.
            Row(gap: xs, padding_x: xs, padding_y: sm) {
                Row(gap: 0, frame: 48, justify: center, action: ask_to_leave, id: "emergency-back") {
                    Icon("chevron.left", size: 24, color: text, label: t("common:back"))
                }
                Text(t("emergency:screenTitle"), style: title, color: text, lines: 1, fill: true,
                     id: "emergency-title")
            }
            if load_failed {
                // Reading the saved emergency failed: said so, with Retry, and Back as the way out.
                Column(gap: md, padding: xl, align: center, id: "emergency-load-failed") {
                    Text(t("emergency:loadFailed.title"), style: title, color: text, align: center)
                    Text(t("emergency:loadFailed.message"), style: modal_text, color: text_secondary, align: center)
                    Row(look: [card, dialog_button], gap: 0, justify: center, action: retry, id: "emergency-load-retry",
                        background: primary) {
                        Text(t("emergency:loadFailed.retry"), style: body_bold, color: on_primary)
                    }
                }
            } else {
                Scroll(gap: lg, padding: lg, background: background, padding_bottom: xxxl) {
                    // The timer card: red when time's up. Its text is full white, at body size
                    // under the countdown: it's read in a panic.
                    Card(look: timer, background: if expired { emergency_active } else { timer }, padding_x: xl, padding_y: lg) {
                        Text(timer_label, style: note, weight: semibold, tracking: 1, upper: true, color: on_status,
                             align: center, id: "emergency-timer-label")
                        Text(timer, style: countdown, color: on_status, id: "emergency-timer")
                        Text(timer_hint, style: body, weight: medium, color: on_status, align: center, margin_top: xs)
                        Progress(progress, height: 10, radius: round, color: on_status, track: overlay, margin_top: sm)
                        Text(t("emergency:timer.stepsProgress", checked: self.steps_done(), total: steps.len()), style: body,
                             weight: medium, color: on_status, align: center, id: "emergency-progress")
                    }
                    if self.direction().is_some() {
                        Card(look: direction) {
                            Text(self.direction(), look: direction_text)
                        }
                    }
                    // Calling for help is the most urgent action: first, largest, raised and red.
                    // Found ends the search: solid green too, but shorter and flat.
                    Column(gap: md) {
                        Row(look: card, gap: md, justify: center, action: call, id: "emergency-call-911",
                            background: emergency_active, shadow: 6, padding_x: xl, padding_y: 20) {
                            Icon("phone.fill", size: 28, color: on_status, decorative: true)
                            Text(t("emergency:actions.call911"), style: headline, color: on_status)
                        }
                        Row(look: card, gap: sm, justify: center, action: found, id: "emergency-found",
                            background: success, padding_x: xl, padding_y: lg) {
                            Icon("checkmark.circle.fill", size: 22, color: on_status, decorative: true)
                            Text(t("emergency:actions.foundSafe"), style: action, color: on_status)
                        }
                        Row(gap: sm) {
                            Column(look: [card, tile], gap: xs, align: center, fill: true, action: readout, id: "emergency-readout") {
                                Icon("doc.text.fill", size: 24, color: primary_text, decorative: true)
                                Text(t("emergency:actions.infoSheet"), style: body_bold, color: text, align: center)
                            }
                            Column(look: [card, tile], gap: xs, align: center, fill: true, action: alert_circle,
                                   id: "emergency-alert-contacts") {
                                Icon("bell.fill", size: 24, color: primary_text, decorative: true)
                                Text(t("emergency:actions.alertCircle"), style: body_bold, color: text, align: center)
                            }
                        }
                    }
                    // What they're wearing, after the actions: at rest one line, the question and
                    // Hide, with why it's asked under it. Once written it stays, under its question,
                    // and Hide goes: what was written for 911 can't be hidden away.
                    if show_wearing {
                        Card(look: card, border: input_border, padding_start: md, padding_end: if wearing.is_empty() { 0 } else { md },
                             padding_y: sm) {
                            Row(gap: sm, align: top) {
                                // Level with the first line: the label once written, the field's
                                // middle at rest.
                                Icon("tshirt.fill", size: 20, color: primary_text, decorative: true,
                                     margin_top: if wearing.is_empty() { 14 } else { 2 })
                                Column(gap: 0, fill: true) {
                                    if !wearing.is_empty() {
                                        Text(t("emergency:wearing.label"), style: note, weight: semibold, color: text)
                                    }
                                    Row(gap: 0) {
                                        TextField(wearing, placeholder: t("emergency:wearing.label"), id: "emergency-wearing-input",
                                                  style: body, placeholder_color: text,
                                                  background: surface, border: surface, padding_x: 0,
                                                  capitalize: sentences, on_change: wearing_changed, fill: true)
                                        if wearing.is_empty() {
                                            Text(t("emergency:wearing.hide"), style: body_bold, color: accent,
                                                 action: dismiss_wearing, id: "emergency-wearing-dismiss", padding_x: md, padding_y: md)
                                        }
                                    }
                                    Text(t("emergency:wearing.hint"), style: caption, color: text_secondary)
                                }
                            }
                        }
                    }
                    // The search protocol.
                    Column(gap: sm) {
                        Row(gap: 0, margin_bottom: xs) {
                            Text(t("emergency:checklist.title"), style: title, color: text, fill: true)
                            Text(format!("{}/{}", self.steps_done(), steps.len()), style: body_bold, color: text_secondary)
                        }
                        for step, index in steps {
                            // A done step steps back (the quiet surface, the plain border, secondary
                            // ink, struck through); the green check says it's done. An urgent one
                            // still to do has a red border, a red number and a PRIORITY badge.
                            // A checkbox to TalkBack and VoiceOver, read as "Done" / "Not done" (the
                            // native apps' Checkbox role and state).
                            Row(look: card, gap: md, align: top, action: toggle(index), id: format!("emergency-step-{}", step.id),
                                checked: step.checked,
                                value: step.state,
                                background: if step.checked { surface_variant } else { surface },
                                border: if step.urgent && !step.checked { error } else { border },
                                border_width: if step.urgent && !step.checked { 2 } else { 1 }, padding: md) {
                                if step.checked {
                                    Icon("checkmark", look: badge, size: 14, color: on_status, decorative: true,
                                         background: success, margin_top: xxs)
                                } else {
                                    Text(step.number, look: badge, style: caption, weight: bold, margin_top: xxs,
                                         color: if step.urgent { error } else { step_number },
                                         background: if step.urgent { urgent_wash } else { step_number_bg },
                                         border: if step.urgent { error } else { step_number_bg },
                                         border_width: if step.urgent { 1.5 } else { 1 })
                                }
                                Column(gap: xs, fill: true) {
                                    Row(gap: sm) {
                                        if step.checked {
                                            Text(step.title, style: body_bold, color: text_secondary, strike: true, fill: true)
                                        } else {
                                            Text(step.title, style: body_bold, color: text, fill: true)
                                        }
                                        if step.urgent && !step.checked {
                                            Text(t("emergency:checklist.priority"), style: small, weight: bold,
                                                 tracking: 0.5, color: on_status, radius: radius_sm,
                                                 background: error_fill, padding_x: sm, padding_y: xxs)
                                        }
                                    }
                                    Text(step.description, style: step_text, color: text_secondary)
                                    // A tip, at body size and in ink: useful advice, not the
                                    // smallest text on the screen.
                                    if !step.hint.is_empty() {
                                        Row(gap: sm, align: top, margin_top: xxs) {
                                            Icon("lightbulb.fill", size: 18, color: primary_text, decorative: true, margin_top: 3)
                                            Text(step.hint, style: body, color: text, fill: true)
                                        }
                                    }
                                    // "Check familiar places" with saved places: lists them.
                                    if step.id == "familiar_places" && !places.is_empty() && !step.checked {
                                        Divider(color: border, margin_top: sm)
                                        Text(t("emergency:checklist.savedPlaces"), style: small, weight: semibold,
                                             tracking: 0.4, upper: true, color: text_secondary)
                                        Text(step.places, style: caption, color: accent, lines: 2)
                                    }
                                }
                            }
                        }
                    }
                    // When you find them.
                    Card(look: [panel, tips]) {
                        Text(t("emergency:tips.title"), style: body_bold, color: tips_title)
                        Text(tips, style: tips, color: tips_text, lines: 5)
                    }
                }
            }
            Dialog(shown: modal == FOUND, heading: t("emergency:modal.found.title"), message: t("emergency:modal.found.message")) {
                top {
                    Icon("checkmark.circle.fill", look: [card, found], size: 40, color: success, decorative: true)
                }
                ModalButton(words: t("common:ok"), tag: "emergency-modal-found-ok", tone: success, tap: dismiss)
            }
            // Two choices, then a third set apart. Keep Searching is the safe one, the only filled
            // button; Leave is outlined and says the timer keeps running; End Emergency, the
            // destructive one, is a red link below a rule.
            Dialog(shown: modal == LEAVE, heading: t("emergency:modal.leave.title"), message: t("emergency:modal.leave.message")) {
                // The message promises the timer goes on; with notifications off its alerts won't come.
                if notifications_off {
                    Text(t("emergency:modal.leave.notificationsOff"), style: modal_text, color: error, align: center,
                         id: "emergency-modal-leave-notifications-off")
                    // Where to turn them on; back from there, the warning goes if they are.
                    Text(t("common:openSettings"), style: body_bold, color: tint, align: center, action: notification_settings,
                         id: "emergency-modal-leave-notifications-settings", padding: md)
                }
                Column(gap: sm, margin_top: xs) {
                    Row(look: [card, dialog_button], gap: 0, justify: center, action: dismiss, id: "emergency-modal-leave-stay",
                        background: primary) {
                        Text(t("emergency:modal.leave.stay"), style: body_bold, color: on_primary, align: center)
                    }
                    Row(look: [card, dialog_button], gap: 0, justify: center, action: leave, id: "emergency-modal-leave-leave",
                        background: surface, border: input_border) {
                        Text(t("emergency:modal.leave.leave"), style: body_bold, color: accent, align: center)
                    }
                }
                Divider(color: border)
                Text(t("emergency:modal.leave.end"), style: body_bold, color: error, action: end,
                     id: "emergency-modal-leave-end", padding: md)
            }
            Dialog(shown: modal == CATCH_UP_WARNING || modal == CATCH_UP_EXPIRED, heading: self.catch_up_title(),
                   message: self.catch_up_body()) {
                ModalButton(words: t("common:ok"), tag: "emergency-modal-catchup-ok",
                            tone: if modal == CATCH_UP_EXPIRED { error_fill } else { primary }, tap: dismiss)
            }
            Dialog(shown: modal == NO_CONTACTS || modal == SMS_ERROR, heading: info_title, message: info_message) {
                ModalButton(words: t("common:ok"), tag: "emergency-modal-info-ok", tone: primary, tap: dismiss)
            }
        }
    }
}

/// The search's countdown on the lock screen and in the shade, as a foreground service: with it
/// the process stays up, and the alerts' timer runs, while the phone sleeps. It ends when the
/// window does, wherever the app's clock says that is (the test seam moves it).
pub(crate) fn show_countdown(active: &ActiveEmergency) {
    let Some(started) = active.started_at_ms() else { return };
    let left_ms = started + SEARCH_WINDOW_SECONDS * 1000 - AppClock::now_ms();
    ferrotwin_notifications::show_ongoing(ongoing(left_ms));
}

/// The ongoing notification, in the hand-written app's words (CountdownService): they name the
/// emergency number, and a phone updated from it shows the same.
fn ongoing(left_ms: i64) -> ferrotwin_notifications::Ongoing {
    ferrotwin_notifications::Ongoing {
        channel: ONGOING_CHANNEL.into(),
        title: t!("emergency:ongoing.title"),
        body: t!("emergency:ongoing.body"),
        ends_at_ms: Some(ferrotwin_notifications::now_ms() + left_ms),
        ended_title: t!("emergency:ongoing.expiredTitle"),
        ended_body: t!("emergency:ongoing.expiredBody"),
    }
}

/// At launch, with a search the last process left running. If the screen was showing when the
/// process died or the phone went off, nothing was armed and no time away was noted:
/// EmergencyAway counts it from the start, schedules what's still to come, and the alert that
/// came due meanwhile is posted now (4b034f8, the hand-written app's BootReceiver). Left the
/// usual way, the alerts were armed then and went off on time: they're armed again, and nothing
/// that already went off is posted a second time.
pub(crate) fn resume(active: &ActiveEmergency) {
    let now = AppClock::now_ms();
    let away_noted = store().setting(nijii_core::Store::EMERGENCY_AWAY_FROM).map(|v| v.is_some_and(|v| !v.is_empty()));
    let armed = match away_noted {
        Ok(true) => away().left(now).is_ok(),
        _ => match away().restarted(now) {
            Ok(due) => {
                if let Some(alert) = due {
                    // The same id as its scheduled copy, so one replaces the other.
                    crate::Notifier.schedule(vec![ScheduledAlert { alert, fire_at_ms: now }]);
                }
                true
            }
            Err(_) => false,
        },
    };
    if !armed {
        if let Some(started) = active.started_at_ms() {
            crate::Notifier.schedule(alerts_to_schedule(started, now));
        }
    }
    show_countdown(active);
}

/// The search is over: nothing more goes off, and the countdown comes down.
pub(crate) fn search_over() {
    let _ = away().ended();
    ferrotwin_notifications::hide_ongoing();
}

/// A countdown alert's vibration, as nijii's: a short double buzz for the warning, a long one
/// when time's up.
fn buzz(alert: CountdownAlert) {
    ferrotwin_haptics::play(match alert {
        CountdownAlert::Warning => Haptic::Warning,
        CountdownAlert::Expired => Haptic::Alarm,
    });
}

/// An instant as nijii stores it: RFC 3339 in UTC.
fn iso(ms: i64) -> String {
    chrono_like_iso(ms)
}

/// "2026-10-06T16:00:00.000Z" without a time crate: days from the civil calendar.
fn chrono_like_iso(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Howard Hinnant's days-to-civil.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z", rem / 3600, rem / 60 % 60, rem % 60, ms.rem_euclid(1000))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

    use crate::home::{should_ask_for_exact_alarms, HomeModel};
    use ferrotwin_links::{LinksPlatform, TextResult};
    use ferrotwin_notifications::{Alert, Channel, NotificationsPlatform, Ongoing};

    /// What the app asked the phone for.
    struct Phone {
        alerts: Mutex<Vec<Alert>>,
        ongoing: Mutex<Option<Ongoing>>,
        /// Calls to cancel_all, which takes down what went off too.
        cleared: AtomicUsize,
        /// Whether a dialer takes a call: an iPad's doesn't.
        dials: AtomicBool,
        /// The links opened (the dialer's tel: URIs).
        opened: Mutex<Vec<String>>,
        text: Mutex<TextResult>,
        /// Whether notifications are allowed.
        notifications: AtomicBool,
        /// What exact_alarms answers: Android's setting, or none on iOS.
        exact: Mutex<Option<bool>>,
        /// Times the system's exact-alarm page opened.
        exact_pages: AtomicUsize,
        /// What was felt.
        haptics: Mutex<Vec<Haptic>>,
        /// Calls to open_settings.
        settings_pages: AtomicUsize,
        /// What cancel_legacy was given.
        legacy: Mutex<Vec<ferrotwin_notifications::LegacyIds>>,
    }

    impl LinksPlatform for Phone {
        fn open_url(&self, id: u64, url: String) {
            self.opened.lock().unwrap().push(url);
            ferrotwin_links::links_open_finished(id, self.dials.load(Ordering::SeqCst));
        }
        fn compose_text(&self, _: Vec<String>, _: String) {
            ferrotwin_links::links_text_finished(*self.text.lock().unwrap());
        }
    }

    impl NotificationsPlatform for Phone {
        fn enabled(&self) -> bool {
            self.notifications.load(Ordering::SeqCst)
        }
        fn exact_alarms(&self) -> Option<bool> {
            *self.exact.lock().unwrap()
        }
        fn open_exact_alarm_settings(&self) -> bool {
            let opens = *self.exact.lock().unwrap() == Some(false);
            self.exact_pages.fetch_add(opens as usize, Ordering::SeqCst);
            opens
        }
        fn request_permission(&self) {}
        fn create_channel(&self, _: Channel) {}
        fn schedule(&self, alert: Alert) {
            let mut alerts = self.alerts.lock().unwrap();
            alerts.retain(|a| a.id != alert.id);
            alerts.push(alert);
        }
        fn cancel(&self, id: u32) {
            self.alerts.lock().unwrap().retain(|a| a.id != id);
        }
        fn cancel_all(&self) {
            self.alerts.lock().unwrap().clear();
            self.cleared.fetch_add(1, Ordering::SeqCst);
        }
        fn show_ongoing(&self, ongoing: Ongoing) -> bool {
            *self.ongoing.lock().unwrap() = Some(ongoing);
            true
        }
        fn hide_ongoing(&self) {
            *self.ongoing.lock().unwrap() = None;
        }
        fn open_settings(&self) -> bool {
            self.settings_pages.fetch_add(1, Ordering::SeqCst);
            true
        }
        fn cancel_legacy(&self, ids: ferrotwin_notifications::LegacyIds) {
            self.legacy.lock().unwrap().push(ids);
        }
        fn delete_channel(&self, _: String) {}
        fn watch_extras(&self, _: Vec<String>) {}
    }

    impl ferrotwin_haptics::HapticsPlatform for Phone {
        fn play(&self, haptic: Haptic) {
            self.haptics.lock().unwrap().push(haptic);
        }
    }

    /// One app in the process, so one test at a time: the app started, no search running, and a
    /// clock frozen at the same moment.
    struct App {
        phone: Arc<Phone>,
        _serial: MutexGuard<'static, ()>,
        _english: std::sync::RwLockReadGuard<'static, ()>,
    }

    fn app() -> App {
        static SERIAL: Mutex<()> = Mutex::new(());
        static PHONE: OnceLock<Arc<Phone>> = OnceLock::new();
        let serial = SERIAL.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let phone = PHONE
            .get_or_init(|| {
                let dir = std::env::temp_dir().join(format!("nijii-countdown-{}", std::process::id()));
                ferrotwin::platform::platform_started(dir.to_string_lossy().into(), "en-US".into(), false, 0, true);
                let phone = Arc::new(Phone {
                    alerts: Mutex::default(),
                    ongoing: Mutex::default(),
                    cleared: AtomicUsize::new(0),
                    dials: AtomicBool::new(true),
                    opened: Mutex::default(),
                    text: Mutex::new(TextResult::HandedOff),
                    notifications: AtomicBool::new(true),
                    exact: Mutex::new(Some(true)),
                    exact_pages: AtomicUsize::new(0),
                    haptics: Mutex::default(),
                    settings_pages: AtomicUsize::new(0),
                    legacy: Mutex::default(),
                });
                ferrotwin_notifications::install_notifications_platform(phone.clone());
                ferrotwin_links::install_links_platform(phone.clone());
                ferrotwin_haptics::install_haptics_platform(phone.clone());
                crate::start();
                phone
            })
            .clone();
        AppClock::set_test_seams(true);
        AppClock::handle_link("backtosafety://debug/clock?at=2026-11-02T17:00:00Z");
        let _ = store().clear_active_emergency();
        let _ = away().ended();
        EmergencyModel::shared().update(|m| m.active = None);
        ferrotwin::navigation::reset(crate::home::Home::ROUTE);
        phone.alerts.lock().unwrap().clear();
        *phone.ongoing.lock().unwrap() = None;
        phone.dials.store(true, Ordering::SeqCst);
        phone.opened.lock().unwrap().clear();
        EmergencyModel::shared().update(|m| {
            m.load_failed = false;
            m.modal.clear();
        });
        phone.notifications.store(true, Ordering::SeqCst);
        *phone.exact.lock().unwrap() = Some(true);
        phone.exact_pages.store(0, Ordering::SeqCst);
        App { phone, _serial: serial, _english: crate::english_for_this_test() }
    }

    /// TwinLifecycle's order on the screen: enter, start, then a tick each second.
    fn open_search() -> Arc<EmergencyModel> {
        let model = EmergencyModel::shared();
        model.update(|m| m.entered());
        model.update(|m| m.shown());
        model.update(|m| m.tick());
        model
    }

    /// Onboarded, with no answer yet: what Home's dialog about exact alarms needs from the store.
    fn onboarded_and_unasked() {
        store().clear_all_data().unwrap();
        for step in nijii_core::Store::ONBOARDING_STEPS {
            store().complete_step(step).unwrap();
        }
    }

    /// Home asks about exact alarms only when it has something to say and nothing's in the way.
    #[test]
    fn home_asks_about_exact_alarms_only_when_it_helps() {
        let app = app();
        store().clear_all_data().unwrap();
        *app.phone.exact.lock().unwrap() = Some(false);
        assert!(!should_ask_for_exact_alarms(true), "over onboarding");

        onboarded_and_unasked();
        assert!(should_ask_for_exact_alarms(true));
        assert!(!should_ask_for_exact_alarms(false), "on the first Home of the process");
        *app.phone.exact.lock().unwrap() = Some(true);
        assert!(!should_ask_for_exact_alarms(true), "they're allowed");
        *app.phone.exact.lock().unwrap() = None;
        assert!(!should_ask_for_exact_alarms(true), "iOS has no such setting");
        *app.phone.exact.lock().unwrap() = Some(false);
        app.phone.notifications.store(false, Ordering::SeqCst);
        assert!(!should_ask_for_exact_alarms(true), "notifications aren't allowed yet");
        app.phone.notifications.store(true, Ordering::SeqCst);

        open_search();
        assert!(store().active_emergency().unwrap().is_some());
        assert!(!should_ask_for_exact_alarms(true), "during a search");
    }

    /// Not on the Home that opening the app shows, resumed or not: only once Home is back from
    /// another screen.
    #[test]
    fn home_asks_about_exact_alarms_only_back_from_another_screen() {
        let _app = app();
        let home = HomeModel::new();
        let back = || home.with_state(|m| m.back_on_home());
        home.appeared();
        assert!(!back(), "the first Home of the process");
        home.check_exact_alarms();
        assert!(!back(), "resumed");
        home.appeared();
        assert!(back(), "back from another screen");
        home.check_exact_alarms();
        assert!(back(), "and resumed there");
    }

    /// Either answer ends it: it's stored, so it doesn't come back after a restart.
    #[test]
    fn home_asks_about_exact_alarms_once() {
        let app = app();
        *app.phone.exact.lock().unwrap() = Some(false);
        let home = HomeModel::shared();

        onboarded_and_unasked();
        home.allow_exact_alarms();
        assert_eq!(app.phone.exact_pages.load(Ordering::SeqCst), 1);
        assert!(!should_ask_for_exact_alarms(true));

        onboarded_and_unasked();
        home.exact_alarms_answered();
        assert_eq!(app.phone.exact_pages.load(Ordering::SeqCst), 1, "not now opens nothing");
        assert!(!should_ask_for_exact_alarms(true));
    }

    /// With exact alarms off, as they start from Android 14, a search starts and its countdown and
    /// alerts go out all the same, and nothing opens the system's page over it.
    #[test]
    fn a_search_never_waits_on_exact_alarms() {
        let app = app();
        *app.phone.exact.lock().unwrap() = Some(false);

        let model = open_search();
        assert!(model.with_state(|m| m.active.is_some()), "the search started");
        assert!(app.phone.ongoing.lock().unwrap().is_some(), "with its countdown");
        model.update(|m| m.left());
        assert_eq!(app.phone.alerts.lock().unwrap().len(), 2, "both alerts are set, on time or late");
        assert_eq!(app.phone.exact_pages.load(Ordering::SeqCst), 0);
    }

    /// A resume alone (the shade pulled down, a link opened) calls none of the screen's hooks,
    /// so the next tick still alerts on a mark passed meanwhile, as nijii's countdown does
    /// across ON_PAUSE/ON_RESUME. Stopped and started again, the countdown is re-read and what
    /// came due is EmergencyAway's catch-up, not an in-app alert.
    #[test]
    fn a_mark_passed_while_paused_alerts_once() {
        let _app = app();
        static ALERTS: AtomicUsize = AtomicUsize::new(0);
        nijii_core::analytics::Analytics::set_sink(|name, _| {
            if name == "countdown_alert" {
                ALERTS.fetch_add(1, Ordering::SeqCst);
            }
        });

        let model = open_search();
        // The link pauses and resumes the activity: no hook runs, only the next tick.
        AppClock::handle_link("backtosafety://debug/clock?advance=610");
        model.update(|m| m.tick());
        assert_eq!(ALERTS.load(Ordering::SeqCst), 1, "the 5-minute warning");

        // Stopped (the app in the background) and started again.
        model.update(|m| m.left());
        AppClock::handle_link("backtosafety://debug/clock?advance=60");
        model.update(|m| m.shown());
        model.update(|m| m.tick());
        assert_eq!(ALERTS.load(Ordering::SeqCst), 1, "no in-app alert for time spent away");
        nijii_core::analytics::Analytics::clear_sink();
    }

    /// The process died with the search on the screen (a panic aborts by design), or the phone
    /// restarted: nothing was armed, as only leaving the screen arms. A new process has to.
    #[test]
    fn a_new_process_arms_a_running_search() {
        let app = app();
        open_search();
        assert!(app.phone.alerts.lock().unwrap().is_empty(), "on the screen, the screen alerts");

        crate::start();

        let alerts = app.phone.alerts.lock().unwrap().clone();
        assert_eq!(alerts.len(), 2, "the warning and time's up: {alerts:?}");
        assert!(app.phone.ongoing.lock().unwrap().is_some(), "the countdown is back on the lock screen");
    }

    /// A launch re-arms by replacing, not cancelling: "time to call 911" may be in the shade
    /// already, and iOS's cancel_all finishes after what's scheduled next, so it could take that.
    #[test]
    fn arming_again_replaces_and_clears_nothing() {
        let app = app();
        let model = open_search();
        model.update(|m| m.left());
        let cleared = app.phone.cleared.load(Ordering::SeqCst);
        crate::start();
        crate::start();
        assert_eq!(app.phone.alerts.lock().unwrap().len(), 2);
        assert_eq!(app.phone.cleared.load(Ordering::SeqCst), cleared);
    }

    /// With the search on, the ongoing countdown holds the process in Doze: without it the
    /// alerts' timer stops with the phone locked.
    #[test]
    fn the_ongoing_countdown_runs_with_the_search() {
        let app = app();
        let model = open_search();
        let ongoing = app.phone.ongoing.lock().unwrap().clone().expect("started with the search");
        // The hand-written app's words (CountdownService), which name the emergency number.
        assert_eq!((ongoing.title.as_str(), ongoing.body.as_str()), ("Emergency In Progress", "Keep searching. If they're not found when the timer ends, call 911."));
        assert_eq!(ongoing.ended_title, "Time to Call 911");
        let left = ongoing.ends_at_ms.unwrap() - ferrotwin_notifications::now_ms();
        assert!((14 * 60_000..=15 * 60_000 + 1000).contains(&left), "{left} ms left");

        // Back again: still the same search, still the same end.
        model.update(|m| m.left());
        model.update(|m| m.entered());
        assert!(app.phone.ongoing.lock().unwrap().is_some());

        model.update(|m| m.ask_to_leave());
        model.update(|m| m.end());
        assert!(app.phone.ongoing.lock().unwrap().is_none(), "gone with the search");
    }

    /// A save that failed leaves EmergencyAway nothing to arm: the alerts still go out, from
    /// what the screen holds.
    #[test]
    fn leaving_a_search_the_store_never_saved_still_arms() {
        let app = app();
        let model = open_search();
        // What a failed save leaves: the search on the screen, not in the store.
        store().clear_active_emergency().unwrap();
        model.update(|m| m.left());
        assert_eq!(app.phone.alerts.lock().unwrap().len(), 2);
        assert!(store().active_emergency().unwrap().is_some(), "saved on the second try");
    }

    #[test]
    fn found_stops_the_countdown() {
        let app = app();
        static ALERTS: AtomicUsize = AtomicUsize::new(0);
        nijii_core::analytics::Analytics::set_sink(|name, _| {
            if name == "countdown_alert" {
                ALERTS.fetch_add(1, Ordering::SeqCst);
            }
        });
        let model = open_search();
        let shown = model.with_state(|m| m.seconds_left);
        model.update(|m| m.found());
        assert!(store().active_emergency().unwrap().is_none());

        // The found dialog stays up across the 5-minute mark.
        AppClock::handle_link("backtosafety://debug/clock?advance=610");
        model.update(|m| m.tick());
        assert_eq!(ALERTS.load(Ordering::SeqCst), 0, "no alert for a search that's over");
        assert_eq!(model.with_state(|m| m.seconds_left), shown, "the countdown stays where it stopped");
        assert!(app.phone.alerts.lock().unwrap().is_empty());
        nijii_core::analytics::Analytics::clear_sink();
    }

    /// A step is a checkbox to screen readers, its state worded "Done" / "Not done", and a tap
    /// on it is felt (the native apps' Checkbox role and haptic).
    #[test]
    fn a_step_says_whether_its_done() {
        let app = app();
        let model = open_search();
        let state = || model.with_state(|m| (m.steps[0].checked, m.steps[0].state.clone()));
        assert_eq!(state(), (false, "Not done".into()));
        app.phone.haptics.lock().unwrap().clear();
        model.update(|m| m.toggle(0));
        assert_eq!(state(), (true, "Done".into()));
        assert_eq!(*app.phone.haptics.lock().unwrap(), [Haptic::Tap]);
        model.update(|m| m.toggle(0));
        assert_eq!(state(), (false, "Not done".into()));
    }

    /// The readout's script shows its blanks as chips: each blank's run is bracketed (set off
    /// by no-break spaces), and the runs say what the plain script (read and copied) says.
    #[test]
    fn the_readout_script_marks_its_blanks() {
        let _app = app();
        store().save_profile(|p| nijii_core::store::ProfileEntity { name: "Ada".into(), ..p }).unwrap();
        let _model = open_search();
        let readout = crate::readout::ReadoutModel::shared();
        readout.update(|r| r.appeared());
        let (runs, script) = readout.with_state(|r| (r.script_runs().into_iter().map(|p| (p.text, p.blank)).collect::<Vec<_>>(), r.script()));
        let blanks: Vec<&String> = runs.iter().filter(|(_, blank)| *blank).map(|(text, _)| text).collect();
        assert!(!blanks.is_empty(), "no location given: a blank to fill in");
        assert!(blanks.iter().all(|b| b.starts_with("\u{a0}[") && b.ends_with("]\u{a0}")), "{blanks:?}");
        let joined: String = runs.iter().map(|(text, _)| text.replace('\u{a0}', "")).collect();
        assert_eq!(joined, script);
    }

    /// Screen readers move a contact up or down the priority order without dragging; the first
    /// has no Move up and the last no Move down.
    #[test]
    fn contacts_move_up_and_down_without_dragging() {
        let _app = app();
        store().clear_all_data().unwrap();
        for name in ["Ana", "Bea", "Cy"] {
            store().add_contact(nijii_core::store::ContactEntity { name: name.into(), phone: "+15550100".into(), ..Default::default() }, None).unwrap();
        }
        let contacts = crate::contacts::ContactsModel::shared();
        contacts.update(|c| c.reload());
        let order = || store().contacts().unwrap().into_iter().map(|c| c.name).collect::<Vec<_>>();
        let ends = || contacts.with_state(|c| c.ends());
        assert_eq!(ends(), [(true, false), (false, false), (false, true)]);

        contacts.update(|c| c.move_up(2));
        assert_eq!(order(), ["Ana", "Cy", "Bea"]);
        contacts.update(|c| c.move_down(0));
        assert_eq!(order(), ["Cy", "Ana", "Bea"]);
        contacts.update(|c| c.move_up(0));
        contacts.update(|c| c.move_down(2));
        assert_eq!(order(), ["Cy", "Ana", "Bea"], "nothing past either end");
    }

    /// The old screen keeps taking taps while AnimatedContent slides it out.
    #[test]
    fn a_tap_on_the_way_out_doesnt_bring_the_search_back() {
        let _app = app();
        let model = open_search();
        model.update(|m| m.found());
        model.update(|m| m.toggle(0));
        assert!(store().active_emergency().unwrap().is_none(), "a checklist tap's save");
        model.update(|m| m.wearing_changed());
        assert!(store().active_emergency().unwrap().is_none(), "typing's save");
        model.update(|m| m.left());
        assert!(store().active_emergency().unwrap().is_none(), "leaving's save");

        let model = open_search();
        model.update(|m| m.ask_to_leave());
        model.update(|m| m.end());
        model.update(|m| m.toggle(0));
        assert!(store().active_emergency().unwrap().is_none(), "after ending, too");
    }

    #[test]
    fn a_second_tap_on_found_does_nothing() {
        let _app = app();
        static ENDED: AtomicUsize = AtomicUsize::new(0);
        nijii_core::analytics::Analytics::set_sink(|name, _| {
            if name == "emergency_completed" {
                ENDED.fetch_add(1, Ordering::SeqCst);
            }
        });
        let model = open_search();
        model.update(|m| m.found());
        model.update(|m| m.found());
        assert_eq!(ENDED.load(Ordering::SeqCst), 1);
        nijii_core::analytics::Analytics::clear_sink();
    }

    /// Deleting everything mid-search: a "call 911" alert for a person who's been deleted.
    #[test]
    fn deleting_everything_ends_the_search() {
        let app = app();
        let model = open_search();
        model.update(|m| m.left());
        assert_eq!(app.phone.alerts.lock().unwrap().len(), 2);

        crate::settings::SettingsModel::shared().update(|s| s.delete_everything());

        assert!(app.phone.alerts.lock().unwrap().is_empty(), "no alert fires after deletion");
        assert!(app.phone.ongoing.lock().unwrap().is_none());
    }

    /// Delete Account forgets the analytics identity, after account_deleted (still the old one)
    /// is sent; a delete that failed keeps it, since nothing was deleted.
    #[test]
    fn deleting_everything_resets_the_analytics_identity() {
        use nijii_core::analytics::Analytics;
        let _app = app();
        let log = Arc::new(Mutex::new(Vec::<String>::new()));
        let (sink, flushes, resets) = (log.clone(), log.clone(), log.clone());
        Analytics::set_sink(move |name, _| sink.lock().unwrap().push(name.to_owned()));
        Analytics::set_flusher(move || flushes.lock().unwrap().push("flush".into()));
        Analytics::set_resetter(move || resets.lock().unwrap().push("reset".into()));
        let _events = Events(Arc::default()); // clears the sink when the test ends

        {
            let _broken = BrokenSettings::now();
            crate::settings::SettingsModel::shared().update(|s| s.delete_everything());
        }
        assert!(!log.lock().unwrap().iter().any(|e| e == "reset"), "a failed delete keeps the identity");

        log.lock().unwrap().clear();
        crate::settings::SettingsModel::shared().update(|s| s.delete_everything());
        let log = log.lock().unwrap().clone();
        let deleted = log.iter().position(|e| e == "settings_account_deleted").expect("account_deleted reported");
        assert_eq!(log[deleted + 1..deleted + 3], ["flush", "reset"], "sent, then forgotten, before anything else");
        Analytics::set_flusher(ferrotwin_posthog::flush);
        Analytics::set_resetter(ferrotwin_posthog::reset);
    }

    /// Onboarding's models are the process's: after Delete Account, onboarding starts again with
    /// nothing of the deleted person in it, as nijii's steps (state in `remember`) do.
    #[test]
    fn deleting_everything_empties_onboarding() {
        use crate::onboarding::{AppearanceModel, ContactModel, NameModel};
        let _app = app();
        let name = NameModel::shared();
        name.set_name("Ada".into());
        name.set_nickname("Addie".into());
        name.save();
        let appearance = AppearanceModel::shared();
        appearance.set_hair("Gray".into());
        appearance.set_marks("A scar".into());
        let contact = ContactModel::shared();
        contact.set_name("Bea".into());
        contact.set_phone("5550100".into());
        assert_eq!(store().profile().unwrap().map(|p| p.name), Some("Ada".into()));

        crate::settings::SettingsModel::shared().update(|s| s.delete_everything());

        assert_eq!((name.name(), name.nickname()), (String::new(), String::new()));
        assert_eq!((appearance.hair(), appearance.marks()), (String::new(), String::new()));
        assert_eq!((contact.name(), contact.phone()), (String::new(), String::new()));
    }

    /// The 911 fallback hangs on the phone's answer, which an iPad gives only after trying.
    #[test]
    fn a_phone_that_cant_dial_says_so() {
        let app = app();
        static FAILED: AtomicUsize = AtomicUsize::new(0);
        nijii_core::analytics::Analytics::set_sink(|name, _| {
            if name == "dial_failed" {
                FAILED.fetch_add(1, Ordering::SeqCst);
            }
        });
        let model = open_search();
        model.update(|m| m.call());
        ferrotwin::task::settle();
        assert_eq!(FAILED.load(Ordering::SeqCst), 0);
        app.phone.dials.store(false, Ordering::SeqCst);
        model.update(|m| m.call());
        ferrotwin::task::settle();
        assert_eq!(FAILED.load(Ordering::SeqCst), 1);
        nijii_core::analytics::Analytics::clear_sink();
    }

    /// iOS's sheet can say a text failed, and the caregiver thinks the circle knows.
    #[test]
    fn a_text_that_failed_says_so() {
        let app = app();
        store().add_contact(nijii_core::store::ContactEntity { name: "Ana".into(), phone: "+15550100".into(), ..Default::default() }, None).unwrap();
        let model = open_search();
        for (result, shown) in [(TextResult::Failed, SMS_ERROR), (TextResult::Unavailable, SMS_ERROR), (TextResult::HandedOff, ""), (TextResult::Cancelled, ""), (TextResult::Sent, "")] {
            *app.phone.text.lock().unwrap() = result;
            model.update(|m| m.modal.clear());
            model.update(|m| m.alert_circle());
            ferrotwin::task::settle();
            assert_eq!(model.with_state(|m| m.modal.clone()), shown, "{result:?}");
        }
    }

    /// A tapped alert goes to the search, if it's still running (nijii's App.kt).
    #[test]
    fn a_tapped_alert_opens_the_search() {
        let _app = app();
        onboarded_and_unasked();
        ferrotwin_notifications::notification_opened(2);
        ferrotwin::task::settle();
        assert_eq!(ferrotwin::navigation::current().as_deref(), Some(crate::home::Home::ROUTE), "no search to open");
        open_search();
        ferrotwin_notifications::notification_opened(2);
        ferrotwin::task::settle();
        assert_eq!(ferrotwin::navigation::current().as_deref(), Some(Emergency::ROUTE));
    }

    /// The hand-written app's countdown alerts don't outlive the update: launch takes them down,
    /// by its ids, so its "Time to call 911" can't go off after Found here.
    #[test]
    fn launch_takes_down_the_hand_written_apps_alerts() {
        let app = app();
        let ids = ferrotwin_notifications::LegacyIds { android: vec![99, 100, 101], ios: vec!["countdown-warning".into(), "countdown-expired".into()] };
        let legacy = app.phone.legacy.lock().unwrap().clone();
        // Other tests launch again (a restart); each launch takes down the same ones.
        assert!(!legacy.is_empty() && legacy.iter().all(|l| *l == ids), "{legacy:?}");
    }

    /// A tap on one of its alerts still in the shade opens the search, as it did there; with no
    /// search running it does nothing.
    #[test]
    fn a_tapped_hand_written_alert_opens_the_search() {
        let _app = app();
        onboarded_and_unasked();
        let tap = || ferrotwin_notifications::LegacyTap { identifier: Some("countdown-expired".into()), extras: Default::default() };
        ferrotwin_notifications::notification_legacy_opened(tap());
        ferrotwin::task::settle();
        assert_eq!(ferrotwin::navigation::current().as_deref(), Some(crate::home::Home::ROUTE), "no search to open");
        open_search();
        ferrotwin::navigation::reset(crate::home::Home::ROUTE);
        ferrotwin_notifications::notification_legacy_opened(tap());
        ferrotwin::task::settle();
        assert_eq!(ferrotwin::navigation::current().as_deref(), Some(Emergency::ROUTE));
    }

    /// Events by name, while a test runs: the sink is the process's.
    struct Events(Arc<Mutex<Vec<(String, serde_json::Map<String, serde_json::Value>)>>>);

    impl Events {
        fn record() -> Events {
            let events = Arc::new(Mutex::new(Vec::new()));
            let sink = events.clone();
            nijii_core::analytics::Analytics::set_sink(move |name, properties| sink.lock().unwrap().push((name.to_owned(), properties.clone())));
            Events(events)
        }

        fn named(&self, name: &str) -> Vec<serde_json::Map<String, serde_json::Value>> {
            self.0.lock().unwrap().iter().filter(|(n, _)| n == name).map(|(_, p)| p.clone()).collect()
        }
    }

    impl Drop for Events {
        fn drop(&mut self) {
            nijii_core::analytics::Analytics::clear_sink();
        }
    }

    /// Makes the store's reads of the running emergency (a setting) fail until dropped.
    struct BrokenSettings;

    impl BrokenSettings {
        fn now() -> BrokenSettings {
            store().execute_sql("ALTER TABLE settings RENAME TO settings_gone").unwrap();
            BrokenSettings
        }
    }

    impl Drop for BrokenSettings {
        fn drop(&mut self) {
            store().execute_sql("ALTER TABLE settings_gone RENAME TO settings").unwrap();
        }
    }

    /// A failed read of the running emergency is not "no emergency": nothing new is started over
    /// it (its start, its incident, its countdown); the screen says so and Retry finds it.
    #[test]
    fn a_failed_read_never_starts_a_new_search() {
        let _app = app();
        let model = open_search();
        let started = model.with_state(|m| m.active.clone()).unwrap();
        let incidents = store().incidents().unwrap().len();
        model.update(|m| m.left());
        EmergencyModel::shared().update(|m| m.active = None);
        let events = Events::record();

        {
            let _broken = BrokenSettings::now();
            let model = open_search();
            assert!(model.with_state(|m| m.load_failed), "says it couldn't load");
            assert!(model.with_state(|m| m.active.is_none()));
            assert!(events.named("emergency_started").is_empty(), "started nothing");
            let failed = events.named("save_failed");
            assert_eq!(failed.len(), 1);
            assert_eq!((failed[0]["screen"].as_str(), failed[0]["action"].as_str()), (Some("emergency"), Some("load")));
            // Leaving it or tapping Retry while it still fails changes nothing either.
            model.update(|m| m.left());
            model.update(|m| m.retry());
            assert!(model.with_state(|m| m.load_failed));
        }
        assert_eq!(store().incidents().unwrap().len(), incidents, "no new incident");

        let model = EmergencyModel::shared();
        model.update(|m| m.retry());
        assert!(!model.with_state(|m| m.load_failed));
        assert_eq!(model.with_state(|m| m.active.clone()).map(|a| a.started_at), Some(started.started_at), "the same search");
        assert!(events.named("emergency_started").is_empty());
    }

    /// The search on the screen is still the one running when a later read fails (back from the
    /// readout, say): it stays, and nothing replaces it.
    #[test]
    fn a_failed_read_keeps_the_search_on_the_screen() {
        let _app = app();
        let model = open_search();
        let started = model.with_state(|m| m.active.clone()).unwrap().started_at;
        let _broken = BrokenSettings::now();
        model.update(|m| m.entered());
        assert!(!model.with_state(|m| m.load_failed));
        assert_eq!(model.with_state(|m| m.active.clone()).map(|a| a.started_at), Some(started));
    }

    /// Back on the failed screen leaves at once: there's no search to leave running.
    #[test]
    fn back_from_a_failed_load_leaves_without_asking() {
        let _app = app();
        ferrotwin::navigation::push(Emergency::ROUTE);
        let model = {
            let _broken = BrokenSettings::now();
            open_search()
        };
        model.update(|m| m.ask_to_leave());
        assert_eq!(model.with_state(|m| m.modal.clone()), "");
        assert_eq!(ferrotwin::navigation::current().as_deref(), Some(crate::home::Home::ROUTE));
    }

    /// "911 called", its step and the incident's outcome only once the dialer opened (an iPad
    /// has none), with the real time since the start, not the countdown's (capped at 15 min).
    #[test]
    fn calling_counts_only_once_the_dialer_opened() {
        let app = app();
        let events = Events::record();
        let model = open_search();
        let call_911 = |m: &Emergency| m.steps.iter().any(|s| s.id == "call_911" && s.checked);

        app.phone.dials.store(false, Ordering::SeqCst);
        model.update(|m| m.call());
        ferrotwin::task::settle();
        assert!(events.named("emergency_911_called").is_empty());
        assert!(!model.with_state(call_911), "the step stays to do");
        let incident = || store().incidents().unwrap().into_iter().last().unwrap();
        assert_ne!(incident().outcome.as_deref(), Some("911_called"));
        assert_eq!(events.named("dial_failed").len(), 1);

        app.phone.dials.store(true, Ordering::SeqCst);
        AppClock::handle_link("backtosafety://debug/clock?advance=1000");
        model.update(|m| m.call());
        ferrotwin::task::settle();
        let called = events.named("emergency_911_called");
        assert_eq!(called.len(), 1);
        assert_eq!(called[0]["seconds_elapsed"], 1000, "the time since the start");
        assert!(model.with_state(call_911));
        assert_eq!(incident().outcome.as_deref(), Some("911_called"));
        assert_eq!(app.phone.opened.lock().unwrap().last().map(String::as_str), Some("tel:911"));
    }

    /// Every dial keeps a stored number's extension, as a pause the dialer understands.
    #[test]
    fn dialing_keeps_the_extension() {
        let app = app();
        crate::analytics::dial("(555) 123-4567 ext. 89", DialTarget::Contact, "contacts");
        ferrotwin::task::settle();
        assert_eq!(app.phone.opened.lock().unwrap().last().map(String::as_str), Some("tel:5551234567,89"));
    }

    /// The process died with the screen showing (or the phone went off), and the warning came
    /// due meanwhile: nothing was armed and no time away noted, so the next launch posts it at
    /// once and arms the rest (the hand-written app's BootReceiver, 4b034f8). Once only: a later
    /// launch doesn't post it again.
    #[test]
    fn a_new_process_posts_the_alert_that_came_due() {
        let app = app();
        open_search();
        AppClock::handle_link("backtosafety://debug/clock?advance=660");
        crate::start();
        let alerts = app.phone.alerts.lock().unwrap().clone();
        let now = ferrotwin_notifications::now_ms();
        let warning = alerts.iter().find(|a| a.id == 1).expect("the warning is posted");
        assert!(warning.at_ms <= now + 1000, "now, not later: {}", warning.at_ms - now);
        assert!(alerts.iter().any(|a| a.id == 2 && a.at_ms > now), "time's up still to come");

        app.phone.alerts.lock().unwrap().clear();
        crate::start();
        let alerts = app.phone.alerts.lock().unwrap().clone();
        assert!(alerts.iter().all(|a| a.id != 1), "posted once: {alerts:?}");
        assert!(alerts.iter().any(|a| a.id == 2));
    }

    /// Left the usual way, the alerts went off on time: a new process re-arms, and posts nothing
    /// that went off already.
    #[test]
    fn a_new_process_doesnt_post_again_what_went_off() {
        let app = app();
        let model = open_search();
        model.update(|m| m.left());
        AppClock::handle_link("backtosafety://debug/clock?advance=660");
        app.phone.alerts.lock().unwrap().clear();
        crate::start();
        let alerts = app.phone.alerts.lock().unwrap().clone();
        assert!(alerts.iter().all(|a| a.id != 1), "{alerts:?}");
    }

    /// With notifications off, the Leave dialog says the alerts won't come (release builds; the
    /// debuggable ones never ask for the permission).
    #[test]
    fn leaving_with_notifications_off_says_the_alerts_wont_come() {
        let app = app();
        let model = open_search();
        let release = |on: bool| ferrotwin::platform::platform_started(String::new(), "en-US".into(), false, 0, !on);
        release(true);
        app.phone.notifications.store(false, Ordering::SeqCst);
        model.update(|m| m.ask_to_leave());
        let off = model.with_state(|m| m.notifications_off);
        model.update(|m| m.dismiss());
        app.phone.notifications.store(true, Ordering::SeqCst);
        model.update(|m| m.ask_to_leave());
        let on = model.with_state(|m| m.notifications_off);
        model.update(|m| m.dismiss());
        app.phone.notifications.store(false, Ordering::SeqCst);
        release(false);
        model.update(|m| m.ask_to_leave());
        let debuggable = model.with_state(|m| m.notifications_off);
        release(false);
        assert!(off, "warned");
        assert!(!on, "nothing to warn of");
        assert!(!debuggable, "debuggable builds never ask");
    }

    /// The warning's Open Settings goes to the app's notification settings, and back from
    /// there with them on, the dialog stops warning (as both native apps).
    #[test]
    fn the_leave_warning_opens_notification_settings() {
        let app = app();
        let model = open_search();
        let release = |on: bool| ferrotwin::platform::platform_started(String::new(), "en-US".into(), false, 0, !on);
        release(true);
        app.phone.notifications.store(false, Ordering::SeqCst);
        model.update(|m| m.ask_to_leave());
        let pages = app.phone.settings_pages.load(Ordering::SeqCst);
        model.update(|m| m.notification_settings());
        let opened = app.phone.settings_pages.load(Ordering::SeqCst) - pages;
        app.phone.notifications.store(true, Ordering::SeqCst);
        model.update(|m| m.shown());
        let (warned, modal) = model.with_state(|m| (m.notifications_off, m.modal.clone()));
        release(false);
        assert_eq!(opened, 1);
        assert!(!warned, "turned on there: no warning");
        assert_eq!(modal, LEAVE, "the dialog stays up");
    }

    /// A tapped alert brings back the screen already on the stack (under the readout), never a
    /// second one; a failed read still opens it (it says so); before onboarding, nothing.
    #[test]
    fn a_tapped_alert_brings_back_the_one_search_screen() {
        let _app = app();
        onboarded_and_unasked();
        ferrotwin::navigation::push(Emergency::ROUTE);
        open_search();
        ferrotwin::navigation::push(crate::readout::Readout::ROUTE);
        ferrotwin_notifications::notification_opened(1);
        ferrotwin::task::settle();
        let stack = ferrotwin::navigation::stack();
        assert_eq!(stack.iter().filter(|r| *r == Emergency::ROUTE).count(), 1, "{stack:?}");
        assert_eq!(ferrotwin::navigation::current().as_deref(), Some(Emergency::ROUTE));

        ferrotwin::navigation::reset(crate::home::Home::ROUTE);
        {
            let _broken = BrokenSettings::now();
            ferrotwin_notifications::notification_opened(1);
            ferrotwin::task::settle();
        }
        assert_eq!(ferrotwin::navigation::current().as_deref(), Some(Emergency::ROUTE), "opened on a failed read");

        ferrotwin::navigation::reset(crate::home::Home::ROUTE);
        store().execute_sql("UPDATE onboarding SET completed = 0 WHERE step = 'complete'").unwrap();
        ferrotwin_notifications::notification_opened(1);
        ferrotwin::task::settle();
        store().execute_sql("UPDATE onboarding SET completed = 1 WHERE step = 'complete'").unwrap();
        assert_eq!(ferrotwin::navigation::current().as_deref(), Some(crate::home::Home::ROUTE), "not over onboarding");
    }

    /// Saving a new photo removes the old one, and Delete Account every photo and the picker's
    /// temporary files: the person's face is in each.
    #[test]
    fn photos_go_when_replaced_and_with_the_account() {
        let _app = app();
        let dir = ferrotwin::platform::data_dir();
        let temp = dir.parent().unwrap().join("cache");
        std::fs::create_dir_all(&temp).unwrap();
        let file = |path: std::path::PathBuf| {
            std::fs::write(&path, b"jpeg").unwrap();
            path
        };
        let uri = |path: &std::path::Path| format!("file://{}", path.display());
        let old = file(dir.join("profile_photo_1.jpg"));
        store().save_profile(|mut p| {
            p.photo_uri = Some(uri(&old));
            p
        }).unwrap();
        // A new photo picked (kept beside the old one), with the picker's leftovers.
        let new = file(dir.join("profile_photo_2.jpg"));
        let picked = file(temp.join("ferrotwin_photo_3.jpg"));
        let cropped = file(temp.join("cropped123.jpg"));
        let other = file(temp.join("unrelated.txt"));
        store().save_profile(|mut p| {
            p.photo_uri = Some(uri(&new));
            p
        }).unwrap();
        assert!(!old.exists(), "the replaced photo");
        assert!(new.exists(), "the one the profile shows");
        assert!(!picked.exists() && !cropped.exists(), "the picker's temporary files");

        crate::settings::SettingsModel::shared().update(|s| s.delete_everything());
        assert!(!new.exists(), "Delete Account takes the last one");
        assert!(other.exists(), "nothing else");
    }

    /// A database that can't open starts the app on a store that fails every call: the
    /// emergency screen says it couldn't load, and nothing panics.
    #[test]
    fn a_database_that_cant_open_shows_errors_not_a_crash() {
        let dir = std::env::temp_dir().join(format!("nijii-unopenable-{}", std::process::id()));
        std::fs::write(&dir, b"a file where the folder should be").unwrap();
        let store = crate::open_store(&dir.join("SQLite/nijii.db"));
        std::fs::remove_file(&dir).unwrap();
        assert!(store.is_failed());
        assert!(store.active_emergency().is_err());
        assert!(store.is_onboarded().is_err());
    }

    /// EmergencyAway leans on nothing here but its scheduler: alerts keep their distance from
    /// now, on the phone's clock, whatever the app's says.
    #[test]
    fn alerts_keep_their_distance_on_the_phones_clock() {
        let app = app();
        let started = AppClock::now_ms();
        crate::Notifier.schedule(nijii_core::alerts::alerts_to_schedule(started, started));
        let alerts = app.phone.alerts.lock().unwrap().clone();
        let left = alerts.last().unwrap().at_ms - ferrotwin_notifications::now_ms();
        assert!((14 * 60_000..=15 * 60_000 + 1000).contains(&left), "{left} ms left");
    }
}
