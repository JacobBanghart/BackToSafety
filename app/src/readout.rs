//! The 911 info sheet (at d494e28, the native app's android/app/.../readout/ReadoutScreen.kt): call 911, the script to read
//! to dispatch, and everything about the person, the last-seen time, their contacts, and the
//! Silver Alert note. nijii-core writes the script, what's missing from it and the copy block.

use nijii_core::clock::AppClock;
use nijii_core::readout::{self, ReadoutInput, VehicleCheckKind};
use nijii_core::Profile;

use nijii_core::alerts::DialTarget;

use crate::analytics::{self, Event};
use crate::{local_clock, local_date, local_date_time, store, today, translator};
use ferrotwin::t;

ferrotwin::screen! {
    pub struct Readout {
        profile: Option<Profile>,
        last_seen: Option<String>,
        expanded: bool,
        /// "script" or "all" for a moment after copying.
        copied: String,
        copied_at: i64,
        chips: Vec<InfoChip>,
        marks: Vec<InfoRow>,
        medical: Vec<InfoRow>,
        communication: Vec<InfoRow>,
        devices: Vec<InfoRow>,
        contacts: Vec<ContactRow>,
        phones: Vec<String>,
        /// The script in runs, its blanks marked (shown as chips).
        script_parts: Vec<ScriptRun>,
    }

    pub struct ScriptRun {
        pub text: String,
        pub blank: bool,
    }

    pub struct InfoRow {
        pub label: String,
        pub value: String,
    }

    pub struct InfoChip {
        pub label: String,
        pub value: String,
    }

    pub struct ContactRow {
        pub name: String,
        pub detail: String,
        pub phone: String,
        pub tag: String,
        /// "Call John Smith": the number alone doesn't say who answers.
        pub call_label: String,
    }

    impl Readout {
        fn photo(&self) -> String { self.profile.as_ref().and_then(|p| p.photo_uri.clone()).unwrap_or_default() }

        pub(crate) fn appeared(&mut self) {
            let store = store();
            let contacts = store.emergency_contacts().unwrap_or_default();
            // Last seen is when the active emergency started.
            self.last_seen = store.active_emergency().ok().flatten().and_then(|e| e.started_at_ms()).map(local_date_time);
            let p = store.profile().ok().flatten();
            let t = translator("readout");
            let rows = |pairs: Vec<(&str, Option<String>)>| -> Vec<InfoRow> {
                pairs
                    .into_iter()
                    .filter_map(|(key, value)| value.filter(|v| !v.is_empty()).map(|value| InfoRow { label: t.t(key), value }))
                    .collect()
            };
            if let Some(p) = &p {
                let hand = p.dominant_hand.clone().filter(|h| !h.is_empty() && h != "unknown");
                let mut chips = Vec::new();
                for (key, value) in [
                    ("sections.appearance.height", p.height.clone()),
                    ("sections.appearance.weight", p.weight.clone()),
                    ("sections.appearance.hair", p.hair_color.clone()),
                    ("sections.appearance.eyes", p.eye_color.clone()),
                ] {
                    if let Some(value) = value.filter(|v| !v.is_empty()) {
                        chips.push(InfoChip { label: t.t(key), value });
                    }
                }
                if let Some(hand) = hand {
                    let side = if hand == "left" { "sections.appearance.handLeft" } else { "sections.appearance.handRight" };
                    chips.push(InfoChip { label: t.t("sections.appearance.dominantHand"), value: t.t(side) });
                }
                if let Some(level) = p.mobility_level.clone().filter(|m| !m.is_empty()) {
                    chips.push(InfoChip { label: t.t("sections.appearance.mobility"), value: nijii_core::mobility::describe_mobility(&level, &t) });
                }
                self.chips = chips;
                self.marks = rows(vec![("sections.appearance.identifyingMarks", p.identifying_marks.clone())]);
                self.medical = rows(vec![
                    ("sections.medical.conditions", p.medical_conditions.clone()),
                    ("sections.medical.medications", p.medications.clone()),
                    ("sections.medical.allergies", p.allergies.clone()),
                    ("sections.medical.cognitiveStatus", p.cognitive_status.clone()),
                ]);
                self.communication = rows(vec![
                    ("sections.communication.communication", p.communication_preference.clone()),
                    ("sections.communication.approach", p.approach_guidance.clone()),
                    ("sections.communication.escalation", p.escalation_signs.clone()),
                    ("sections.communication.deescalation", p.deescalation_techniques.clone()),
                    ("sections.communication.likes", p.likes.clone()),
                    ("sections.communication.triggers", p.dislikes_triggers.clone()),
                    ("sections.communication.safeWord", p.safe_word.clone()),
                ]);
                self.devices = rows(vec![
                    ("sections.devices.locator", p.locative_device_info.clone()),
                    ("sections.devices.idBracelet", p.id_bracelets.clone()),
                    ("sections.devices.medicAlertId", p.medic_alert_id.clone()),
                ]);
            }
            self.profile = p;
            self.phones = contacts.iter().map(|c| c.phone.clone()).collect();
            self.contacts = contacts
                .iter()
                .enumerate()
                .map(|(i, c)| ContactRow {
                    name: c.name.clone(),
                    detail: c.relationship.clone().filter(|r| !r.is_empty()).unwrap_or_else(|| {
                        c.role.as_ref().map(|r| ferrotwin::i18n::format(&format!("contacts:roles.{r}"), &[])).unwrap_or_default()
                    }),
                    phone: nijii_core::phone::format_phone_number(&c.phone),
                    tag: format!("readout-contact-{i}-call"),
                    call_label: t!("contacts:actions.callName", name = c.name.clone()),
                })
                .collect();
            self.script_parts = self.script_runs();
        }

        fn input(&self) -> Option<ReadoutInput> {
            // The clock and day for the spoken script ("9:00 AM today"), as nijii's readout gives them.
            let started = store().active_emergency().ok().flatten().and_then(|e| e.started_at_ms());
            self.profile.clone().map(|profile| ReadoutInput {
                profile,
                last_seen_time: self.last_seen.clone(),
                today: today(),
                last_seen_clock: started.map(local_clock),
                last_seen_date: started.map(local_date),
            })
        }

        fn back(&mut self) {
            analytics::screen_viewed("home", "readout_back");
            ferrotwin::navigation::back();
        }

        fn call_911(&mut self) {
            analytics::event(Event::Readout_911_Called);
            analytics::dial(&t!("common:emergencyNumber"), DialTarget::Emergency, "readout");
        }

        fn toggle_script(&mut self) {
            self.expanded = !self.expanded;
        }

        pub(crate) fn script(&self) -> String {
            self.input().map(|i| readout::build_script(&i, &translator("readout"))).unwrap_or_default()
        }

        /// The script in runs, each blank (the location, an unknown time) as the native apps show
        /// it: in brackets, set off by no-break spaces, for a bold chip on the tertiary container.
        pub(crate) fn script_runs(&self) -> Vec<ScriptRun> {
            let parts = self.input().map(|i| readout::build_script_parts(&i, &translator("readout"))).unwrap_or_default();
            parts
                .into_iter()
                .map(|p| ScriptRun { text: if p.blank { format!("\u{a0}[{}]\u{a0}", p.text) } else { p.text }, blank: p.blank })
                .collect()
        }

        fn has_missing(&self) -> bool {
            self.input().is_some_and(|i| !readout::missing_script_details(&i, &translator("readout")).is_empty())
        }

        fn missing(&self) -> String {
            let details = self.input().map(|i| readout::missing_script_details(&i, &translator("readout"))).unwrap_or_default();
            t!("readout:sections.script.missingDetails", details = details.join(", "))
        }

        fn copy_script(&mut self) {
            let script = self.script();
            self.copy(&script, "script");
        }

        fn copy_all(&mut self) {
            let block = self.input().map(|i| readout::build_copy_block(&i, &translator("readout"))).unwrap_or_default();
            self.copy(&block, "all");
        }

        /// Copies the script ("script") or the whole block ("all"), and shows "Copied" for a moment.
        fn copy(&mut self, text: &str, what: &str) {
            if copy(text, what) {
                self.copied = what.into();
                self.copied_at = AppClock::now_ms();
            }
        }

        /// "Copied" shows for a moment.
        fn tick(&mut self) {
            if !self.copied.is_empty() && AppClock::now_ms() - self.copied_at >= 1800 {
                self.copied.clear();
            }
        }

        fn call_contact(&mut self, index: u32) {
            if let Some(phone) = self.phones.get(index as usize) {
                analytics::event(Event::ReadoutContactCalled);
                analytics::dial(phone, DialTarget::Contact, "readout");
            }
        }

        fn call_hotline(&mut self) {
            if let Some(h) = self.profile.as_ref().and_then(|p| p.medic_alert_hotline.clone()) {
                analytics::event(Event::ReadoutMedicalertHotlineCalled);
                analytics::dial(&nijii_core::phone::strip_phone_formatting(&h), DialTarget::Medicalert, "readout");
            }
        }

        fn name(&self) -> String { self.profile.as_ref().map(|p| p.name.clone()).unwrap_or_default() }
        fn has_nickname(&self) -> bool { self.profile.as_ref().is_some_and(|p| p.nickname.as_deref().is_some_and(|n| !n.is_empty())) }
        fn goes_by(&self) -> String {
            let n = self.profile.as_ref().and_then(|p| p.nickname.clone()).unwrap_or_default();
            t!("readout:sections.identity.goesBy", nickname = n)
        }
        fn has_dob(&self) -> bool { self.profile.as_ref().is_some_and(|p| p.date_of_birth.as_deref().is_some_and(|d| !d.is_empty())) }
        fn dob(&self) -> String {
            let d = self.profile.as_ref().and_then(|p| p.date_of_birth.clone()).unwrap_or_default();
            t!("readout:sections.identity.dob", dob = d)
        }
        fn needs_vehicle(&self) -> bool {
            readout::needs_vehicle_check(self.profile.as_ref().and_then(|p| p.mobility_level.as_deref()))
        }
        fn vehicle_note(&self) -> String {
            let level = self.profile.as_ref().and_then(|p| p.mobility_level.clone()).unwrap_or_default();
            match readout::vehicle_check_kind(&level) {
                VehicleCheckKind::Vehicle => t!("readout:vehicleCheck.vehicle"),
                VehicleCheckKind::Aid => t!("readout:vehicleCheck.aid"),
            }
        }
        fn has_hotline(&self) -> bool { self.profile.as_ref().is_some_and(|p| p.medic_alert_hotline.as_deref().is_some_and(|h| !h.is_empty())) }
        fn hotline(&self) -> String { self.profile.as_ref().and_then(|p| p.medic_alert_hotline.clone()).unwrap_or_default() }
    }

    // A readout card's title: its symbol in the section's tint, the words in ink at 14 (12 read
    // as fine print). Green is kept for status (Found, a copied script, call buttons).
    component SectionTitle(symbol, heading, tint_color) {
        Row(gap: xs, fill: true, margin_bottom: xs) {
            Icon(symbol, size: 16, color: tint_color, decorative: true)
            Text(heading, style: section, color: text, upper: true)
        }
    }

    // A readout card: a hairline border, radius lg, lg inside, xs between; its title first.
    component Section(symbol, heading, tint_color) {
        Card(border_width: 0.5, padding: lg, gap: xs) {
            SectionTitle(symbol: symbol, heading: heading, tint_color: tint_color)
            children
        }
    }

    component InfoLine(heading, value) {
        Column(padding_bottom: sm) {
            Divider(look: rule, margin_bottom: sm)
            Text(heading, style: info_label, color: text_secondary, upper: true, margin_bottom: xxs)
            Text(value, style: modal_text, color: text, lines: 4)
        }
    }

    component Warn(words, symbol_size) {
        Row(look: [card, warning_note], gap: sm, align: top) {
            Icon("exclamationmark.triangle.fill", size: symbol_size, color: warning, decorative: true)
            Text(words, style: field, color: warning_text, fill: true)
        }
    }

    view(on_enter: appeared, every_second: tick) {
        Column(background: background) {
            ScreenHeader(heading: t("readout:screenTitle"), tag: "readout-title", back_tag: "readout-back")
            Scroll(gap: md, padding: lg, background: background, padding_bottom: 28) {
                // Call 911: the most prominent action, the solid red of the search screen's.
                Row(look: card, gap: sm, justify: center, action: call_911, id: "readout-call-911", background: emergency_active,
                    radius: radius_lg, shadow: 2, padding_x: 0, padding_y: lg) {
                    Icon("phone.fill", size: 22, color: on_status, decorative: true)
                    Text(t("readout:callButton"), style: body_large, weight: bold, color: on_status)
                }
                Card(border_width: 0.5, padding: lg, gap: xs) {
                    Row(gap: 0, action: toggle_script, id: "readout-script-toggle", fill: true, padding_y: md) {
                        SectionTitle(symbol: "phone.connection.fill", heading: t("readout:sections.script.label"),
                                     tint_color: primary_text, margin_bottom: 0)
                        Icon(if expanded { "chevron.up" } else { "chevron.down" }, size: 16, color: text_secondary, decorative: true)
                    }
                    if expanded {
                        Text(t("readout:sections.script.hint"), style: caption, color: text_secondary, margin_top: xxs,
                             margin_bottom: xs)
                        // What is read to the dispatcher, at a comfortable reading size.
                        // Blanks are gaps the caller fills in aloud: filled chips, said by their
                        // shape and brackets rather than by color. Screen readers (and the copy) get
                        // the plain script, its blanks in brackets.
                        Text(style: body_large, color: text, id: "readout-script-text", label: script) {
                            for part in script_parts {
                                if part.blank {
                                    Span(part.text, color: on_tertiary_container, background: tertiary_container, weight: bold)
                                } else {
                                    Span(part.text)
                                }
                            }
                        }
                        if has_missing {
                            // The one prompt that improves the script: a callout at body size.
                            Row(look: card, gap: sm, align: top, background: callout_bg, border: callout_border, padding: md,
                                margin_top: md) {
                                Icon("info.circle.fill", size: 18, color: warning, decorative: true, margin_top: 3)
                                Text(missing, style: body, weight: medium, color: text, id: "readout-script-missing", fill: true)
                            }
                        }
                    } else {
                        Text(t("readout:sections.script.collapsed"), style: caption, color: text_secondary, margin_top: xxs,
                             margin_bottom: xs)
                    }
                }
                // The people to call come straight after the script, before who is missing: a call
                // is the most urgent thing here, and under the identity card it fell below the fold
                // at large text.
                if !contacts.is_empty() {
                    Section(symbol: "phone.fill", heading: t("readout:contacts.title"), tint_color: primary_text) {
                        for contact, index in contacts {
                            Divider(color: border, margin_bottom: sm)
                            Row(gap: md) {
                                Column(gap: 2, fill: true) {
                                    Text(contact.name, style: body_bold, color: text)
                                    Text(contact.detail, style: caption, color: text_secondary)
                                }
                                // A full-size button (56, 18 bold): calling the family is a key
                                // action under stress.
                                Row(gap: sm, action: call_contact(index), id: contact.tag,
                                    label: contact.call_label, radius: radius_lg, background: success, padding_x: lg,
                                    padding_y: 14) {
                                    Icon("phone.fill", size: 20, color: on_status, decorative: true)
                                    Text(contact.phone, style: body_large, weight: bold, color: on_status)
                                }
                            }
                        }
                    }
                }
                // Who they are.
                Row(look: card, gap: md, border_width: 0.5, padding: lg) {
                    if !self.photo().is_empty() {
                        Column(frame: 80, radius: radius_md) {
                            Photo(photo, size: 80, id: "readout-photo", decorative: true)
                        }
                    }
                    if self.photo().is_empty() {
                        Icon("person.fill", size: 36, color: primary_text, decorative: true, frame: 80, radius: radius_md,
                             background: primary_light)
                    }
                    Column(gap: xs, fill: true) {
                        Text(name, style: headline, color: text, lines: 1)
                        if has_nickname {
                            Text(goes_by, italic: true, color: text_secondary, lines: 1)
                        }
                        if has_dob {
                            Row(gap: xs, margin_top: xxs) {
                                Icon("calendar", size: 12, color: text_secondary, decorative: true)
                                Text(dob, style: caption, color: text_secondary)
                            }
                        }
                    }
                }
                if last_seen.is_some() {
                    Section(symbol: "clock.fill", heading: t("readout:sections.location.title"), tint_color: primary_text) {
                        InfoLine(heading: t("readout:sections.location.time"), value: last_seen)
                    }
                }
                if !chips.is_empty() || !marks.is_empty() {
                    Section(symbol: "eye.fill", heading: t("readout:sections.appearance.title"), tint_color: primary_text) {
                        if !chips.is_empty() {
                            Flow(gap: sm, margin_bottom: xs) {
                                for chip in chips {
                                    Card(radius: radius_md, background: surface_variant, border_width: 0.5, padding_x: md,
                                         padding_y: sm, align: center, min_width: 80) {
                                        Text(chip.label, style: small, color: text_secondary)
                                        Text(chip.value, style: body_bold, color: text, lines: 1)
                                    }
                                }
                            }
                        }
                        if needs_vehicle {
                            Warn(words: vehicle_note, symbol_size: 14, margin_top: sm)
                        }
                        for row in marks {
                            InfoLine(heading: row.label, value: row.value)
                        }
                    }
                }
                Warn(words: t("readout:wearingCard"), symbol_size: 16)
                if !medical.is_empty() {
                    Section(symbol: "cross.fill", heading: t("readout:sections.medical.title"), tint_color: error) {
                        for row in medical {
                            InfoLine(heading: row.label, value: row.value)
                        }
                    }
                }
                if !communication.is_empty() {
                    Section(symbol: "bubble.left.fill", heading: t("readout:sections.communication.title"), tint_color: primary_text) {
                        for row in communication {
                            InfoLine(heading: row.label, value: row.value)
                        }
                    }
                }
                if !devices.is_empty() || self.has_hotline() {
                    Section(symbol: "location.fill", heading: t("readout:sections.devices.title"), tint_color: primary_text) {
                        for row in devices {
                            InfoLine(heading: row.label, value: row.value)
                        }
                        if has_hotline {
                            Column(action: call_hotline, id: "readout-medicalert-hotline", fill: true) {
                                InfoLine(heading: t("readout:sections.devices.medicAlertHotline"), value: hotline)
                            }
                        }
                    }
                }
                Column(gap: sm) {
                    Row(gap: sm, justify: center, action: copy_script, id: "readout-copy-script", radius: radius_lg,
                        background: primary, padding_y: md) {
                        if copied == "script" {
                            Icon("checkmark.circle.fill", size: 18, color: on_primary, decorative: true)
                            Text(t("readout:copiedScriptButton"), color: on_primary)
                        } else {
                            Icon("doc.on.clipboard.fill", size: 18, color: on_primary, decorative: true)
                            Text(t("readout:copyScriptButton"), color: on_primary)
                        }
                    }
                    Row(look: card, gap: sm, justify: center, action: copy_all, id: "readout-copy-all",
                        radius: radius_lg, padding_x: 0, padding_y: md) {
                        if copied == "all" {
                            Icon("checkmark.circle.fill", size: 18, color: success_text, decorative: true)
                            Text(t("readout:copiedFullButton"), color: text)
                        } else {
                            Icon("square.and.arrow.up", size: 18, color: text, decorative: true)
                            Text(t("readout:copyFullButton"), color: text)
                        }
                    }
                }
                Card(look: [panel, silver]) {
                    Text(t("readout:silverAlert.title"), style: body_bold, color: silver_title)
                    Text(t("readout:silverAlert.body"), style: modal_text, color: silver_text)
                }
            }
        }
    }
}

/// Puts the script ("script") or the whole block ("all") on the clipboard and reports it; a copy
/// that fails says so, as Android's toast does: someone about to paste it into a message would
/// otherwise send nothing.
fn copy(text: &str, what: &str) -> bool {
    let script = what == "script";
    let copied = ferrotwin::clipboard::copy(text);
    if copied {
        analytics::event(if script { Event::ReadoutScriptCopied } else { Event::ReadoutDetailsCopied });
    } else {
        let failed = if script { t!("readout:copyScriptFailed") } else { t!("readout:copyDetailsFailed") };
        ferrotwin::dialog::alert(&t!("readout:copyFailed"), &failed, &t!("common:ok"));
    }
    copied
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    use ferrotwin::clipboard::ClipboardPlatform;
    use ferrotwin::dialog::{DateRequest, DialogPresenter, DialogRequest};

    use super::copy;

    struct Clipboard(AtomicBool);
    impl ClipboardPlatform for Clipboard {
        fn copy(&self, _text: String) -> bool {
            self.0.load(Ordering::SeqCst)
        }
    }

    #[derive(Default)]
    struct Dialogs(Mutex<Vec<DialogRequest>>);
    impl DialogPresenter for Dialogs {
        fn present(&self, request: DialogRequest) {
            self.0.lock().unwrap().push(request);
        }
        fn present_date(&self, _request: DateRequest) {}
    }

    /// A copy that fails says so, the script's and the details' each in their words; one that
    /// works doesn't. Android's clipboard can throw; the user would paste nothing.
    #[test]
    fn a_failed_copy_says_so() {
        let _english = crate::english_for_this_test();
        ferrotwin::i18n::install(crate::CATALOG);
        let clipboard = Arc::new(Clipboard(AtomicBool::new(false)));
        ferrotwin::clipboard::clipboard_platform(clipboard.clone());
        let dialogs = Arc::new(Dialogs::default());
        ferrotwin::dialog::dialog_presenter(dialogs.clone());
        let failures = || -> Vec<String> {
            dialogs.0.lock().unwrap().iter().filter(|d| d.title == "Copy Failed").map(|d| d.message.clone()).collect()
        };

        assert!(!copy("script", "script"));
        ferrotwin::dialog::dialog_answered(0);
        assert!(!copy("details", "all"));
        ferrotwin::dialog::dialog_answered(0);
        assert_eq!(failures(), ["Unable to copy the 911 script right now.", "Unable to copy the full details right now."]);

        clipboard.0.store(true, Ordering::SeqCst);
        assert!(copy("script", "script"));
        assert_eq!(failures().len(), 2, "no dialog when it worked");
    }
}
