//! The profile editor (at d494e28, the native app's android/app/.../profile/ProfileScreen.kt): everything about the person,
//! in four sections that open one at a time. Height, weight, the MedicAlert ID and hotline, and
//! the date of birth are formatted as they're typed, by nijii-core.

use nijii_core::mobility::MOBILITY_OPTION_KEYS;
use nijii_core::store::{ProfileEntity, StoreError};
use nijii_core::Store;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::analytics::{self, Event};
use crate::store;
use ferrotwin::t;

/// What a process the OS ended kept of the profile form (Profile::keep_edits).
pub(crate) struct Draft {
    form: ProfileForm,
    mobility: Vec<String>,
    other: String,
    expanded: String,
}

/// The form as #[saved] keeps it: each field by name, in a JSON object. One that no longer
/// reads back (a field renamed by an update) leaves the form as it starts.
macro_rules! saved_form {
    ($($field:ident),*) => {
        impl ferrotwin::saved::Saved for ProfileForm {
            fn save(&self) -> String {
                let mut fields = serde_json::Map::new();
                $(fields.insert(stringify!($field).into(), self.$field.clone().into());)*
                fields.insert("photo_uri".into(), self.photo_uri.clone().into());
                serde_json::Value::Object(fields).to_string()
            }
            fn restore(text: &str) -> Option<Self> {
                let fields: serde_json::Map<String, serde_json::Value> = serde_json::from_str(text).ok()?;
                let text = |name: &str| fields.get(name).and_then(|v| v.as_str()).map(str::to_owned);
                Some(ProfileForm { $($field: text(stringify!($field))?,)* photo_uri: text("photo_uri") })
            }
        }
    };
}
saved_form!(
    name, nickname, date_of_birth, height, weight, hair_color, eye_color, identifying_marks, medical_conditions,
    medications, allergies, cognitive_status, communication_preference, escalation_signs, deescalation_techniques,
    approach_guidance, likes, dislikes_triggers, safe_word, locative_device_info, id_bracelets, medic_alert_id,
    medic_alert_hotline, dominant_hand
);

/// The longest side of a picked photo, as the native apps crop and save it (b7d8fbe): more than
/// any screen shows, and a file and bitmap that stay small.
const MAX_PHOTO_SIDE: u32 = 1024;

/// How a photo pick ended, for the screen that asked.
#[derive(Debug, PartialEq)]
pub(crate) enum Kept {
    /// Moved where the app keeps photos: its file:// URI.
    Photo(String),
    /// Cancelled: nothing to say.
    Nothing,
    /// The picker or cropper failed, or the photo couldn't be kept (a full disk): said, and
    /// reported as save_failed with this error type.
    Failed(&'static str),
}

/// A pick's result, moved where nijii keeps photos by `keep` (crate::keep_photo, which gives None
/// when the move and the copy both fail). The picker failing and the move failing are failures,
/// as the native apps' (9ad1e92); only a cancel is silent.
pub(crate) fn kept(photo: ferrotwin_photos::Photo, keep: impl FnOnce(ferrotwin_photos::Photo) -> Option<String>) -> Kept {
    match photo {
        ferrotwin_photos::Photo::Cancelled => Kept::Nothing,
        ferrotwin_photos::Photo::Failed => Kept::Failed("PickerFailed"),
        picked @ ferrotwin_photos::Photo::Picked { .. } => keep(picked).map_or(Kept::Failed("IoError"), Kept::Photo),
    }
}

/// The photo picker for `screen` (save_failed's screen), capped at MAX_PHOTO_SIDE: `then` gets
/// the kept photo's URI on the UI thread. The move into the files directory runs on a thread of
/// its own (a copy across file systems is disk work). A failure reports save_failed(screen,
/// photo) and alerts with `failed_message`, as the native PhotoPicker's onFailed.
pub(crate) fn pick_photo(
    source: ferrotwin_photos::Source,
    screen: &'static str,
    failed_message: fn() -> String,
    then: impl FnOnce(String) + Send + 'static,
) {
    let options = ferrotwin_photos::PickOptions { max_side: Some(MAX_PHOTO_SIDE) };
    ferrotwin_photos::pick_with(source, options, move |photo| {
        std::thread::spawn(move || {
            let outcome = kept(photo, crate::keep_photo);
            ferrotwin::task::on_main(move || match outcome {
                Kept::Photo(uri) => then(uri),
                Kept::Nothing => {}
                Kept::Failed(error) => {
                    nijii_core::analytics::Analytics::track(
                        Event::SaveFailed,
                        nijii_core::alerts::save_failed_properties(screen, "photo", Some(error)),
                    );
                    ferrotwin::dialog::alert(&t!("common:error"), &failed_message(), &t!("common:ok"));
                }
            });
        });
    });
}

/// A photo picked while Android ended the app (the picker, camera or cropper was up), whose
/// answer came to the new process: kept until the screen that asked shows. That's the
/// onboarding photo step before onboarding is done, Profile after. Its answer can come before
/// the saved fields are given back, so it waits rather than going into a model at once.
static PENDING_PHOTO: Mutex<Option<String>> = Mutex::new(None);

/// Held by tests that go through the pending photo (it's the process's).
#[cfg(test)]
pub(crate) static PENDING_PHOTO_TEST: Mutex<()> = Mutex::new(());

/// ferrotwin-photos' on_pick_after_restart, set in the app's start.
pub(crate) fn picked_after_restart(photo: ferrotwin_photos::Photo) {
    std::thread::spawn(move || {
        let outcome = kept(photo, crate::keep_photo);
        let onboarded = store().is_onboarded().unwrap_or(false);
        ferrotwin::task::on_main(move || match outcome {
            Kept::Photo(uri) => {
                *PENDING_PHOTO.lock().unwrap_or_else(PoisonError::into_inner) = Some(uri);
                if onboarded {
                    ProfileModel::shared().update(|profile| profile.take_pending_photo());
                }
            }
            Kept::Nothing => {}
            Kept::Failed(error) => {
                let (screen, message) = if onboarded {
                    ("profile", t!("profile:errors.photoSaveFailed"))
                } else {
                    ("onboarding_photo", t!("onboarding:photo.saveFailed"))
                };
                nijii_core::analytics::Analytics::track(Event::SaveFailed, nijii_core::alerts::save_failed_properties(screen, "photo", Some(error)));
                ferrotwin::dialog::alert(&t!("common:error"), &message, &t!("common:ok"));
            }
        });
    });
}

#[cfg(test)]
pub(crate) fn set_pending_photo_for_test(uri: &str) {
    *PENDING_PHOTO.lock().unwrap_or_else(PoisonError::into_inner) = Some(uri.into());
}

/// The photo [`picked_after_restart`] kept, once.
pub(crate) fn take_pending_photo() -> Option<String> {
    PENDING_PHOTO.lock().unwrap_or_else(PoisonError::into_inner).take()
}

ferrotwin::screen! {
    pub struct Profile {
        // The edits, the mobility chosen and the open section come back after the OS ends the
        // app (#[saved], as the native form's rememberSaveable); `appeared` keeps them over the
        // store's profile.
        #[saved]
        form: ProfileForm,
        /// The chosen mobility options (nijii's labels), "Other" among them for a custom one.
        #[saved]
        mobility: Vec<String>,
        #[saved]
        mobility_other: String,
        mobility_options: Vec<MobilityChoice>,
        /// The open section: personal, medical, communication or devices; none when empty.
        #[saved]
        expanded: String,
        /// The form and its mobility as loaded, to tell whether leaving loses edits.
        loaded_as: (ProfileForm, String),
        /// The form was built from what the store holds (or holds nothing): only then can Save
        /// write it.
        loaded: bool,
        /// Reading the stored profile failed (not: there is none). No form is shown, Save stays
        /// off, and Retry reads again: an empty form saved over the stored one would lose the
        /// name, medical details and photo (6f27b32, P-22).
        load_failed: bool,
        /// A save is running (off the UI thread): Save says so and can't be tapped again.
        saving: bool,
    }

    /// Everything about the person the form edits, but mobility.
    struct ProfileForm {
        name: String,
        nickname: String,
        date_of_birth: String,
        height: String,
        weight: String,
        hair_color: String,
        eye_color: String,
        identifying_marks: String,
        medical_conditions: String,
        medications: String,
        allergies: String,
        cognitive_status: String,
        communication_preference: String,
        escalation_signs: String,
        deescalation_techniques: String,
        approach_guidance: String,
        likes: String,
        dislikes_triggers: String,
        safe_word: String,
        locative_device_info: String,
        id_bracelets: String,
        medic_alert_id: String,
        medic_alert_hotline: String,
        photo_uri: Option<String>,
        dominant_hand: String,
    }

    pub struct MobilityChoice {
        pub words: String,
        pub tag: String,
        pub chosen: bool,
    }

    impl Profile {
        /// Each visit loads the form once (on_enter: back from the photo picker and its cropper,
        /// or from the phone's home screen, isn't a visit), as nijii's mount effect.
        fn appeared(&mut self) {
            // The first visit in a process: what the model holds is what a process the OS
            // ended kept (#[saved]), or nothing.
            static FIRST_VISIT: AtomicBool = AtomicBool::new(true);
            let kept = FIRST_VISIT.swap(false, Ordering::SeqCst).then(|| self.draft());
            let read = store().profile_entity();
            if let Err(e) = &read {
                analytics::save_failed("profile", "load", e);
            }
            self.load(read);
            if let Some(kept) = kept {
                self.keep_edits(kept);
            }
            self.take_pending_photo();
        }

        /// A photo picked before the OS ended the app goes into the loaded form, as an edit.
        pub(crate) fn take_pending_photo(&mut self) {
            if self.loaded {
                if let Some(uri) = take_pending_photo() {
                    self.form.photo_uri = Some(uri);
                }
            }
        }

        /// The form, its mobility and the open section, as #[saved] keeps them.
        pub(crate) fn draft(&self) -> Draft {
            Draft { form: self.form.clone(), mobility: self.mobility.clone(), other: self.mobility_other.clone(), expanded: self.expanded.clone() }
        }

        /// After a load: edits kept from a process the OS ended go back over the stored profile,
        /// still unsaved (Back asks before losing them). Nothing kept, or nothing loaded (a
        /// failed read shows the error, not edits that can't be saved): the load stands.
        pub(crate) fn keep_edits(&mut self, kept: Draft) {
            if !self.loaded || kept.form == ProfileForm::default() {
                return;
            }
            if (&kept.form, &kept.mobility, &kept.other) == (&self.form, &self.mobility, &self.mobility_other) {
                return;
            }
            self.form = kept.form;
            self.mobility = kept.mobility;
            self.mobility_other = kept.other;
            if !kept.expanded.is_empty() {
                self.expanded = kept.expanded;
            }
            self.rebuild_options();
        }

        /// Retry on the failed view: the same read again.
        fn retry(&mut self) {
            self.appeared();
        }

        /// The form from a read of the stored profile. A failed read builds nothing: the form
        /// keeps what it had, unsaveable, and the screen says it couldn't load.
        fn load(&mut self, read: Result<Option<ProfileEntity>, StoreError>) {
            let p = match read {
                Ok(p) => p.unwrap_or_default(),
                Err(_) => {
                    self.load_failed = true;
                    self.loaded = false;
                    return;
                }
            };
            self.load_failed = false;
            self.loaded = true;
            self.form = ProfileForm {
                name: p.name,
                nickname: p.nickname.unwrap_or_default(),
                date_of_birth: p.date_of_birth.unwrap_or_default(),
                height: p.height.unwrap_or_default(),
                weight: p.weight.unwrap_or_default(),
                hair_color: p.hair_color.unwrap_or_default(),
                eye_color: p.eye_color.unwrap_or_default(),
                identifying_marks: p.identifying_marks.unwrap_or_default(),
                medical_conditions: p.medical_conditions.unwrap_or_default(),
                medications: p.medications.unwrap_or_default(),
                allergies: p.allergies.unwrap_or_default(),
                cognitive_status: p.cognitive_status.unwrap_or_default(),
                communication_preference: p.communication_preference.unwrap_or_default(),
                escalation_signs: p.escalation_signs.unwrap_or_default(),
                deescalation_techniques: p.deescalation_techniques.unwrap_or_default(),
                approach_guidance: p.approach_guidance.unwrap_or_default(),
                likes: p.likes.unwrap_or_default(),
                dislikes_triggers: p.dislikes_triggers.unwrap_or_default(),
                safe_word: p.safe_word.unwrap_or_default(),
                locative_device_info: p.locative_device_info.unwrap_or_default(),
                id_bracelets: p.id_bracelets.unwrap_or_default(),
                medic_alert_id: p.medic_alert_id.unwrap_or_default(),
                medic_alert_hotline: p.medic_alert_hotline.unwrap_or_default(),
                photo_uri: p.photo_uri,
                dominant_hand: p.dominant_hand.filter(|h| !h.is_empty()).unwrap_or_else(|| "unknown".into()),
            };
            let tokens: Vec<String> = p.mobility_level.unwrap_or_default().split(',').map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).collect();
            let known = |t: &str| MOBILITY_OPTION_KEYS.iter().any(|(label, _)| *label == t);
            let custom: Vec<String> = tokens.iter().filter(|t| !known(t)).cloned().collect();
            self.mobility = tokens.iter().filter(|t| known(t)).cloned().collect();
            if !custom.is_empty() {
                self.mobility.push("Other".into());
            }
            self.mobility_other = custom.join(", ");
            self.expanded = "personal".into();
            self.rebuild_options();
            self.loaded_as = self.edits();
        }

        fn rebuild_options(&mut self) {
            self.mobility_options = MOBILITY_OPTION_KEYS
                .iter()
                .map(|(label, key)| MobilityChoice {
                    words: ferrotwin::i18n::format(&format!("profile:{key}"), &[]),
                    tag: format!("profile-mobility-{}", label.to_lowercase().replace(' ', "-")),
                    chosen: self.mobility.iter().any(|m| m == label),
                })
                .collect();
        }

        /// The options chosen, "Other" replaced by its text (profile.tsx resolvedMobility).
        fn resolved_mobility(&self) -> String {
            let mut out: Vec<String> = self.mobility.iter().filter(|m| *m != "Other").cloned().collect();
            if self.mobility.iter().any(|m| m == "Other") && !self.mobility_other.trim().is_empty() {
                out.push(self.mobility_other.trim().to_owned());
            }
            out.join(", ")
        }

        /// The form and its mobility, as `loaded_as` keeps them.
        fn edits(&self) -> (ProfileForm, String) {
            (self.form.clone(), self.resolved_mobility())
        }

        /// Save can be tapped: a form was loaded and no save is running.
        fn can_save(&self) -> bool {
            self.loaded && !self.saving
        }

        fn save_words(&self) -> String {
            if self.saving { t!("profile:saving") } else { t!("profile:save") }
        }

        /// Back: asking first if there are edits (none to lose while failed, or saving).
        fn back(&mut self) {
            if !self.loaded || self.saving || self.edits() == self.loaded_as {
                ferrotwin::navigation::back();
                return;
            }
            ferrotwin::dialog::confirm(
                &t!("profile:unsavedChanges.title"),
                &t!("profile:unsavedChanges.message"),
                &t!("common:keepEditing"),
                &t!("profile:unsavedChanges.confirmLabel"),
                true,
                || {
                    ferrotwin::navigation::back();
                },
            );
        }

        /// Save: refused while nothing was loaded or one is running; an empty name is said. The
        /// write runs off the UI thread, detached so leaving can't cut it off, and Home comes
        /// after it, as nijii's onSaved.
        fn save(&mut self) {
            let Some(write) = self.start_save() else { return };
            let photo = self.has_photo();
            let (medical, medications) = (!self.form.medical_conditions.is_empty(), !self.form.medications.is_empty());
            ferrotwin::task::spawn(ferrotwin::task::blocking(move || write(&store())), move |profile: &mut Profile, saved: Result<(), StoreError>| {
                profile.saving = false;
                match saved {
                    Ok(()) => {
                        analytics::track(Event::ProfileSaved, serde_json::json!({
                            "has_photo": photo, "has_medical": medical, "has_medications": medications,
                        }));
                        profile.loaded_as = profile.edits();
                        ferrotwin::navigation::reset(crate::home::Home::ROUTE);
                    }
                    Err(e) => {
                        analytics::save_failed("profile", "save", &e);
                        ferrotwin::dialog::alert(&t!("common:error"), &t!("common:saveFailed"), &t!("common:ok"));
                    }
                }
            })
            .detach();
        }

        /// The write Save makes, with `saving` set; None when Save can't (nothing loaded, a save
        /// running, an empty name, which is said: name is NOT NULL, nijii's F-38; a MedicAlert
        /// hotline edited into one no phone could dial, said with its section opened to show it).
        /// A hotline as it was loaded is never checked: one an older app saved must not stop the
        /// rest of the profile, a medication say, from being saved.
        fn start_save(&mut self) -> Option<impl FnOnce(&Store) -> Result<(), StoreError> + Send + 'static> {
            if !self.can_save() {
                return None;
            }
            let f = self.form.clone();
            if f.name.trim().is_empty() {
                ferrotwin::dialog::alert(&t!("common:required"), &t!("profile:errors.nameRequired"), &t!("common:ok"));
                return None;
            }
            let hotline = f.medic_alert_hotline.trim();
            let edited = f.medic_alert_hotline != self.loaded_as.0.medic_alert_hotline;
            if edited && !hotline.is_empty() && !nijii_core::phone::is_usable_phone(hotline) {
                self.expanded = "devices".into();
                ferrotwin::dialog::alert(&t!("common:error"), &t!("profile:errors.hotlineInvalid"), &t!("common:ok"));
                return None;
            }
            self.saving = true;
            let mobility = self.resolved_mobility();
            Some(move |store: &Store| write_profile(store, f, mobility))
        }

        /// The platform's date picker, at the date typed (or 1940-01-01), up to today.
        fn pick_dob(&mut self) {
            use chrono::Datelike;
            let day = |d: chrono::NaiveDate| ferrotwin::dialog::Day { year: d.year(), month: d.month(), day: d.day() };
            let initial = nijii_core::age::parse_dob(&self.form.date_of_birth).or_else(|| chrono::NaiveDate::from_ymd_opt(1940, 1, 1));
            let Some(initial) = initial else { return };
            let latest = day(crate::today());
            ferrotwin::dialog::date(day(initial), Some(latest), &t!("profile:dateModal.apply"), &t!("profile:dateModal.cancel"), |picked| {
                if let Some(date) = chrono::NaiveDate::from_ymd_opt(picked.year, picked.month, picked.day) {
                    ProfileModel::shared().update(|p| p.form.date_of_birth = nijii_core::age::format_dob(date));
                }
            });
        }

        fn format_dob(&mut self) { self.form.date_of_birth = nijii_core::formatters::format_dob_input(&self.form.date_of_birth); }
        fn format_height(&mut self) { self.form.height = nijii_core::formatters::format_height_input(&self.form.height); }
        fn format_weight(&mut self) { self.form.weight = nijii_core::formatters::format_weight_input(&self.form.weight); }
        fn format_medic_alert_id(&mut self) { self.form.medic_alert_id = nijii_core::formatters::format_medic_alert_id_input(&self.form.medic_alert_id); }
        fn format_hotline(&mut self) { self.form.medic_alert_hotline = nijii_core::phone::format_phone_input(&self.form.medic_alert_hotline); }

        fn toggle(&mut self, key: &str) {
            self.expanded = if self.expanded == key { String::new() } else { key.into() };
        }
        fn toggle_personal(&mut self) { self.toggle("personal"); }
        fn toggle_medical(&mut self) { self.toggle("medical"); }
        fn toggle_communication(&mut self) { self.toggle("communication"); }
        fn toggle_devices(&mut self) { self.toggle("devices"); }

        fn toggle_mobility(&mut self, index: u32) {
            let Some((label, _)) = MOBILITY_OPTION_KEYS.get(index as usize) else { return };
            if let Some(at) = self.mobility.iter().position(|m| m == label) {
                self.mobility.remove(at);
                if *label == "Other" {
                    self.mobility_other.clear();
                }
            } else {
                self.mobility.push((*label).into());
            }
            self.rebuild_options();
        }

        fn take_photo(&mut self) {
            analytics::event(Event::ProfilePhotoTaken);
            Self::pick(ferrotwin_photos::Source::Camera);
        }
        fn choose_photo(&mut self) {
            analytics::event(Event::ProfilePhotoChosen);
            Self::pick(ferrotwin_photos::Source::Library);
        }
        /// The picked photo goes into the form, as an edit; Save keeps it. One that failed leaves
        /// the form's photo as it was.
        fn pick(source: ferrotwin_photos::Source) {
            pick_photo(source, "profile", || t!("profile:errors.photoSaveFailed"), |uri| {
                ProfileModel::shared().update(|profile| {
                    if profile.loaded {
                        profile.form.photo_uri = Some(uri);
                    }
                });
            });
        }
        fn has_photo(&self) -> bool { self.form.photo_uri.as_deref().is_some_and(|p| !p.is_empty()) }
    }

    component HandChoice(words, tag, chosen, tap) {
        Text(words, look: card, weight: medium, color: if chosen { on_primary } else { text }, action: tap, id: tag,
             radius: radius_lg, background: if chosen { primary } else { clear },
             border: if chosen { primary } else { border }, padding_x: 0, padding_y: sm, align: center)
    }

    // A collapsible section (nijii's Section): a bordered card, md below; its header toggles it;
    // open, its fields lg inside at the sides and below.
    component Section(symbol, heading, tag, tap, open) {
        Card(padding: 0, margin_bottom: md) {
            Row(gap: md, action: tap, id: tag, padding: lg, fill: true) {
                Icon(symbol, size: 16, color: primary_text, decorative: true, frame: 36, radius: round,
                     background: icon_container)
                Text(heading, style: body_bold, color: text, fill: true)
                Icon(if open { "chevron.up" } else { "chevron.down" }, size: 16, color: text_secondary, decorative: true)
            }
            if open {
                Column(padding_x: lg, padding_bottom: lg) { children }
            }
        }
    }

    // A field under its label, lg below (nijii's Group and RnTextField: 48 tall, radius lg, the
    // card's fill); with a hint under the label too.
    component ProfileField(heading, value, hint, tag, field_height?, lines?, capitalize?, keyboard?, on_change?) {
        Column(fill: true, padding_bottom: lg) {
            Text(heading, style: body_bold, color: text, margin_bottom: xs)
            TextField(value, placeholder: hint, id: tag, height: field_height, lines: lines, capitalize: capitalize,
                      keyboard: keyboard, on_change: on_change, radius: radius_lg, padding_x: 13)
        }
    }
    component ProfileNoteField(heading, aside, value, hint, tag, field_height?, lines?, capitalize?, keyboard?, on_change?) {
        Column(padding_bottom: lg) {
            Text(heading, style: body_bold, color: text, margin_bottom: xs)
            Text(aside, style: caption, color: text_secondary, margin_bottom: xs)
            TextField(value, placeholder: hint, id: tag, height: field_height, lines: lines, capitalize: capitalize,
                      keyboard: keyboard, on_change: on_change, radius: radius_lg, padding_x: 13)
        }
    }

    // The photo choices: outlined in the primary ink with their icon, 48 tall.
    component PhotoButton(symbol, words, tag, tap) {
        Row(gap: sm, justify: center, action: tap, id: tag, radius: radius_lg, border: primary_text, height: 48,
            padding_x: lg, fill: false) {
            Icon(symbol, size: 18, color: primary_text, decorative: true)
            Text(words, style: body_bold, color: primary_text, lines: 1)
        }
    }

    view(on_enter: appeared, on_back: back) {
        Column(background: background) {
            SaveHeader(heading: t("profile:screenTitle"), tag: "profile-title", back_tag: "profile-back",
                       save_words: save_words, save_tag: "profile-save", save: save, can_save: self.can_save())
            if load_failed {
                // Reading the stored profile failed: said, with Retry, under the header's Back.
                Column(gap: md, align: center, fill: true, padding: xl, padding_top: 120, id: "profile-load-failed") {
                    Text(t("profile:loadFailed.title"), style: title, color: text, align: center)
                    Text(t("profile:loadFailed.message"), style: modal_text, color: text_secondary, align: center)
                    Text(t("profile:loadFailed.retry"), style: body_bold, color: on_primary, action: retry,
                         id: "profile-load-retry", radius: radius_lg, background: primary, padding_x: lg,
                         padding_y: md, align: center, fill: true)
                }
            }
            if loaded {
            Scroll(gap: 0, padding: lg, padding_bottom: 56, background: background) {
            // The photo.
            Column(align: center, fill: true, padding_bottom: xl) {
                if has_photo {
                    Photo(form.photo_uri.clone().unwrap_or_default(), size: 120, shape: circle, id: "profile-photo",
                          decorative: true, margin_bottom: md)
                }
                if !has_photo {
                    // An empty slot: a tinted fill and a dashed tint outline, on dark as on light.
                    Icon("camera.fill", size: 38, color: primary_text, decorative: true, frame: 120, radius: round,
                         background: primary_light, border: tint, border_width: 2, border_style: dashed,
                         margin_bottom: md)
                }
                Row(gap: md, justify: center) {
                    PhotoButton(symbol: "camera.fill", words: t("profile:takePhoto"), tag: "profile-photo-take",
                                tap: take_photo)
                    PhotoButton(symbol: "photo", words: t("profile:choosePhoto"), tag: "profile-photo-library",
                                tap: choose_photo)
                }
            }
            Section(symbol: "person.fill", heading: t("profile:sections.personal"), tag: "profile-section-personal",
                    tap: toggle_personal, open: expanded == "personal") {
                ProfileField(heading: t("profile:fields.name"), value: form.name,
                             hint: t("profile:fields.namePlaceholder"), tag: "profile-field-name", field_height: 48,
                             capitalize: words)
                ProfileField(heading: t("profile:fields.nickname"), value: form.nickname,
                             hint: t("profile:fields.nicknamePlaceholder"), tag: "profile-field-nickname",
                             field_height: 48, capitalize: words)
                Column(padding_bottom: lg) {
                    Text(t("profile:fields.dateOfBirth"), style: body_bold, color: text, margin_bottom: xs)
                    // The field and the calendar button share one border, as nijii's.
                    Row(look: card, gap: 0, radius: radius_lg, padding_start: 14, padding_end: 14, padding_y: 0) {
                        TextField(form.date_of_birth, placeholder: "MM/DD/YYYY", id: "profile-field-dateOfBirth",
                                  background: clear, border: clear, radius: 0, height: 48, padding_x: 0, keyboard: number,
                                  on_change: format_dob)
                        Row(gap: 0, justify: center, frame: 48, action: pick_dob, id: "profile-dob-calendar",
                            label: t("profile:fields.dateOfBirthPicker"), fill: false) {
                            Icon("calendar", size: 24, color: text_secondary, decorative: true)
                        }
                    }
                }
                Row(gap: md) {
                    ProfileField(heading: t("profile:fields.height"), value: form.height,
                                 hint: t("profile:fields.heightPlaceholder"), tag: "profile-field-height",
                                 field_height: 48, keyboard: number, on_change: format_height)
                    ProfileField(heading: t("profile:fields.weight"), value: form.weight,
                                 hint: t("profile:fields.weightPlaceholder"), tag: "profile-field-weight",
                                 field_height: 48, keyboard: number, on_change: format_weight)
                }
                Row(gap: md) {
                    ProfileField(heading: t("profile:fields.hairColor"), value: form.hair_color,
                                 hint: t("profile:fields.hairColorPlaceholder"), tag: "profile-field-hairColor",
                                 field_height: 48, capitalize: sentences)
                    ProfileField(heading: t("profile:fields.eyeColor"), value: form.eye_color,
                                 hint: t("profile:fields.eyeColorPlaceholder"), tag: "profile-field-eyeColor",
                                 field_height: 48, capitalize: sentences)
                }
                ProfileNoteField(heading: t("profile:fields.identifyingMarks"),
                                 aside: t("profile:fields.identifyingMarksHint"), value: form.identifying_marks,
                                 hint: t("profile:fields.identifyingMarksPlaceholder"),
                                 tag: "profile-field-identifyingMarks", lines: 4, capitalize: sentences)
            }
            Section(symbol: "cross.fill", heading: t("profile:sections.medical"), tag: "profile-section-medical",
                    tap: toggle_medical, open: expanded == "medical") {
                ProfileField(heading: t("profile:fields.medicalConditions"), value: form.medical_conditions,
                             hint: t("profile:fields.medicalConditionsPlaceholder"),
                             tag: "profile-field-medicalConditions", lines: 4, capitalize: sentences)
                ProfileField(heading: t("profile:fields.medications"), value: form.medications,
                             hint: t("profile:fields.medicationsPlaceholder"), tag: "profile-field-medications",
                             lines: 4, capitalize: sentences)
                ProfileField(heading: t("profile:fields.allergies"), value: form.allergies,
                             hint: t("profile:fields.allergiesPlaceholder"), tag: "profile-field-allergies",
                             lines: 4, capitalize: sentences)
                ProfileNoteField(heading: t("profile:fields.cognitiveStatus"),
                                 aside: t("profile:fields.cognitiveStatusHint"), value: form.cognitive_status,
                                 hint: t("profile:fields.cognitiveStatusPlaceholder"),
                                 tag: "profile-field-cognitiveStatus", lines: 4, capitalize: sentences)
                Column(padding_bottom: lg) {
                    Text(t("profile:fields.dominantHand"), style: body_bold, color: text, margin_bottom: xs)
                    Text(t("profile:fields.dominantHandHint"), style: caption, color: text_secondary,
                         margin_bottom: xs)
                    Row(gap: sm) {
                        HandChoice(words: t("profile:fields.dominantHandLeft"), tag: "profile-hand-left",
                                   chosen: form.dominant_hand == "left", tap: set(form.dominant_hand, "left"))
                        HandChoice(words: t("profile:fields.dominantHandRight"), tag: "profile-hand-right",
                                   chosen: form.dominant_hand == "right", tap: set(form.dominant_hand, "right"))
                        HandChoice(words: t("profile:fields.dominantHandUnknown"), tag: "profile-hand-unknown",
                                   chosen: form.dominant_hand == "unknown", tap: set(form.dominant_hand, "unknown"))
                    }
                }
                Column(padding_bottom: lg) {
                    Text(t("profile:fields.mobilityLevel"), style: body_bold, color: text, margin_bottom: xs)
                    Flow(gap: sm) {
                        for option, index in mobility_options {
                            Text(option.words, weight: medium, color: if option.chosen { on_primary } else { text },
                                 action: toggle_mobility(index), id: option.tag, radius: round,
                                 background: if option.chosen { primary } else { clear },
                                 border: if option.chosen { primary } else { border }, padding_x: md, padding_y: xs)
                        }
                    }
                    if mobility.contains(&"Other".to_string()) {
                        TextField(mobility_other, placeholder: t("profile:fields.mobilityOtherPlaceholder"),
                                  id: "profile-mobility-other-text", height: 48, radius: radius_lg, padding_x: 13,
                                  capitalize: sentences, margin_top: sm)
                    }
                }
            }
            Section(symbol: "bubble.left.fill", heading: t("profile:sections.communication"),
                    tag: "profile-section-communication", tap: toggle_communication, open: expanded == "communication") {
                ProfileField(heading: t("profile:fields.communicationPreference"), value: form.communication_preference,
                             hint: t("profile:fields.communicationPreferencePlaceholder"),
                             tag: "profile-field-communicationPreference", lines: 4, capitalize: sentences)
                ProfileNoteField(heading: t("profile:fields.escalationSigns"),
                                 aside: t("profile:fields.escalationSignsHint"), value: form.escalation_signs,
                                 hint: t("profile:fields.escalationSignsPlaceholder"),
                                 tag: "profile-field-escalationSigns", lines: 4, capitalize: sentences)
                ProfileNoteField(heading: t("profile:fields.deescalationTechniques"),
                                 aside: t("profile:fields.deescalationTechniquesHint"),
                                 value: form.deescalation_techniques,
                                 hint: t("profile:fields.deescalationTechniquesPlaceholder"),
                                 tag: "profile-field-deescalationTechniques", lines: 4, capitalize: sentences)
                ProfileField(heading: t("profile:fields.approachGuidance"), value: form.approach_guidance,
                             hint: t("profile:fields.approachGuidancePlaceholder"),
                             tag: "profile-field-approachGuidance", lines: 4, capitalize: sentences)
                ProfileNoteField(heading: t("profile:fields.likes"), aside: t("profile:fields.likesHint"),
                                 value: form.likes, hint: t("profile:fields.likesPlaceholder"),
                                 tag: "profile-field-likes", lines: 4, capitalize: sentences)
                ProfileNoteField(heading: t("profile:fields.dislikesTriggers"),
                                 aside: t("profile:fields.dislikesTriggersHint"), value: form.dislikes_triggers,
                                 hint: t("profile:fields.dislikesTriggersPlaceholder"),
                                 tag: "profile-field-dislikesTriggers", lines: 4, capitalize: sentences)
                ProfileNoteField(heading: t("profile:fields.safeWord"), aside: t("profile:fields.safeWordHint"),
                                 value: form.safe_word, hint: t("profile:fields.safeWordPlaceholder"),
                                 tag: "profile-field-safeWord", field_height: 48, capitalize: sentences)
            }
            Section(symbol: "location.fill", heading: t("profile:sections.devices"), tag: "profile-section-devices",
                    tap: toggle_devices, open: expanded == "devices") {
                ProfileNoteField(heading: t("profile:fields.locativeDeviceInfo"),
                                 aside: t("profile:fields.locativeDeviceInfoHint"), value: form.locative_device_info,
                                 hint: t("profile:fields.locativeDeviceInfoPlaceholder"),
                                 tag: "profile-field-locativeDeviceInfo", lines: 4, capitalize: sentences)
                ProfileNoteField(heading: t("profile:fields.idBracelets"),
                                 aside: t("profile:fields.idBraceletsHint"), value: form.id_bracelets,
                                 hint: t("profile:fields.idBraceletsPlaceholder"),
                                 tag: "profile-field-idBracelets", lines: 4, capitalize: sentences)
                ProfileField(heading: t("profile:fields.medicAlertId"), value: form.medic_alert_id,
                             hint: t("profile:fields.medicAlertIdPlaceholder"),
                             tag: "profile-field-medicAlertId", field_height: 48, capitalize: sentences,
                             on_change: format_medic_alert_id)
                ProfileNoteField(heading: t("profile:fields.medicAlertHotline"),
                                 aside: t("profile:fields.medicAlertHotlineHint"), value: form.medic_alert_hotline,
                                 hint: t("profile:fields.medicAlertHotlinePlaceholder"),
                                 tag: "profile-field-medicAlertHotline", field_height: 48, keyboard: phone,
                                 on_change: format_hotline)
            }
            }
            }
        }
    }
}

/// Save's write: every field the form shows (an empty one cleared), the photo, hand and
/// mobility, over the stored profile in one transaction.
fn write_profile(store: &Store, f: ProfileForm, mobility: String) -> Result<(), StoreError> {
    let v = |s: &str| Some(s.trim().to_owned()).filter(|s| !s.is_empty());
    store.save_profile(|p| ProfileEntity {
        name: f.name.trim().to_owned(),
        nickname: v(&f.nickname),
        date_of_birth: v(&f.date_of_birth),
        height: v(&f.height),
        weight: v(&f.weight),
        hair_color: v(&f.hair_color),
        eye_color: v(&f.eye_color),
        identifying_marks: v(&f.identifying_marks),
        medical_conditions: v(&f.medical_conditions),
        medications: v(&f.medications),
        allergies: v(&f.allergies),
        cognitive_status: v(&f.cognitive_status),
        communication_preference: v(&f.communication_preference),
        escalation_signs: v(&f.escalation_signs),
        deescalation_techniques: v(&f.deescalation_techniques),
        approach_guidance: v(&f.approach_guidance),
        likes: v(&f.likes),
        dislikes_triggers: v(&f.dislikes_triggers),
        safe_word: v(&f.safe_word),
        locative_device_info: v(&f.locative_device_info),
        id_bracelets: v(&f.id_bracelets),
        medic_alert_id: v(&f.medic_alert_id),
        medic_alert_hotline: v(&f.medic_alert_hotline),
        photo_uri: f.photo_uri,
        dominant_hand: Some(f.dominant_hand),
        mobility_level: v(&mobility),
        ..p
    })
}

#[cfg(test)]
mod tests {
    use nijii_core::store::{ProfileEntity, StoreError};
    use nijii_core::Store;

    use super::{kept, Kept, Profile, ProfileForm, PENDING_PHOTO};
    use ferrotwin::saved::Saved;
    use crate::components::says;

    /// A stored profile with what an empty form saved over it would lose.
    fn stored() -> Store {
        ferrotwin::i18n::install(crate::CATALOG);
        let store = Store::open_in_memory().unwrap();
        store
            .save_profile(|p| ProfileEntity {
                name: "Margaret Smith".into(),
                medical_conditions: Some("Dementia".into()),
                photo_uri: Some("file:///data/profile_photo_1.jpg".into()),
                ..p
            })
            .unwrap();
        store
    }

    /// A failed read is not an empty profile: no form, Save off, and nothing typed into what's
    /// showing can be written over the stored profile (6f27b32). Retry's read builds the form.
    #[test]
    fn a_failed_read_never_saves_an_empty_form() {
        let store = stored();
        let mut profile = Profile::default();
        profile.load(Err(StoreError::Closed));
        assert!(profile.load_failed && !profile.loaded && !profile.can_save());

        profile.form.name = "Typed over".into();
        assert!(profile.start_save().is_none(), "Save refused");
        assert!(!profile.saving);
        let kept = store.profile_entity().unwrap().unwrap();
        assert_eq!((kept.name.as_str(), kept.medical_conditions.as_deref()), ("Margaret Smith", Some("Dementia")));

        // Retry: the read works now.
        profile.load(store.profile_entity());
        assert!(!profile.load_failed && profile.can_save());
        assert_eq!(profile.form.medical_conditions, "Dementia");
        profile.form.name = "Maggie Smith".into();
        let write = profile.start_save().expect("saves");
        write(&store).unwrap();
        let saved = store.profile_entity().unwrap().unwrap();
        assert_eq!((saved.name.as_str(), saved.medical_conditions.as_deref()), ("Maggie Smith", Some("Dementia")));
        assert_eq!(saved.photo_uri.as_deref(), Some("file:///data/profile_photo_1.jpg"));
    }

    /// A MedicAlert hotline edited to more digits than a real number (E.164's 15) is refused on
    /// Save, as a contact's number is, and nothing is written; an empty one is fine, and so is one
    /// as it was loaded (#31).
    #[test]
    fn a_hotline_too_long_to_be_real_is_refused() {
        let store = stored();
        let mut profile = Profile::default();
        profile.load(store.profile_entity());
        profile.form.medic_alert_hotline = "5".repeat(16);
        profile.format_hotline();
        assert_eq!(profile.form.medic_alert_hotline, "5".repeat(16), "no digit dropped");
        assert!(profile.start_save().is_none(), "Save refused");
        assert!(!profile.saving);
        assert_eq!(profile.expanded, "devices", "the field is shown");
        assert_eq!(store.profile_entity().unwrap().unwrap().medic_alert_hotline, None);

        profile.form.medic_alert_hotline = "1-888-633-4298".into();
        profile.format_hotline();
        profile.start_save().expect("saves")(&store).unwrap();
        assert_eq!(store.profile_entity().unwrap().unwrap().medic_alert_hotline.as_deref(), Some("(888) 633-4298"));

        profile.saving = false;
        profile.form.medic_alert_hotline.clear();
        assert!(profile.start_save().is_some(), "no hotline");

        // One an older app saved doesn't stop the rest of the profile from being saved.
        store.save_profile(|p| ProfileEntity { medic_alert_hotline: Some("5".repeat(20)), ..p }).unwrap();
        let mut older = Profile::default();
        older.load(store.profile_entity());
        older.form.medications = "Donepezil".into();
        older.start_save().expect("saves")(&store).unwrap();
        assert_eq!(store.profile_entity().unwrap().unwrap().medications.as_deref(), Some("Donepezil"));
    }

    /// The form survives the OS ending the app as text (#[saved]); text that isn't one of its
    /// forms (an older app's) gives nothing back, and the form starts as it does.
    #[test]
    fn the_form_is_kept_as_text() {
        let store = stored();
        let mut profile = Profile::default();
        profile.load(store.profile_entity());
        profile.form.allergies = "Penicillin, \"latex\"".into();
        let restored = ProfileForm::restore(&profile.form.save());
        assert!(restored == Some(profile.form.clone()));
        assert!(ProfileForm::restore("not a form").is_none());
        assert!(ProfileForm::restore("{}").is_none(), "fields missing");
    }

    /// After the OS ends the app on Profile, the next visit keeps the edits it held over the
    /// stored profile, still unsaved (Back asks); with nothing kept, the stored profile shows.
    #[test]
    fn edits_come_back_after_the_os_ends_the_app() {
        let store = stored();
        let mut before = Profile::default();
        before.load(store.profile_entity());
        before.form.name = "Maggie".into();
        before.mobility = vec!["Other".into()];
        before.mobility_other = "Cane".into();
        before.expanded = "medical".into();

        // The new process: #[saved] gave the fields back, then the first visit loads.
        let mut after = Profile { form: before.form.clone(), mobility: before.mobility.clone(), mobility_other: before.mobility_other.clone(), expanded: before.expanded.clone(), ..Profile::default() };
        let kept = after.draft();
        after.load(store.profile_entity());
        after.keep_edits(kept);
        assert_eq!((after.form.name.as_str(), after.form.medical_conditions.as_str()), ("Maggie", "Dementia"));
        assert_eq!((after.mobility_other.as_str(), after.expanded.as_str()), ("Cane", "medical"));
        assert!(after.loaded_as.0.name == "Margaret Smith" && after.edits() != after.loaded_as, "unsaved: Back asks");

        let mut fresh = Profile::default();
        let kept = fresh.draft();
        fresh.load(store.profile_entity());
        fresh.keep_edits(kept);
        assert_eq!(fresh.form.name, "Margaret Smith", "nothing kept: the stored profile");
    }

    /// A photo picked as the OS ended the app goes into the form once it's loaded, as an edit.
    #[test]
    fn a_photo_picked_across_a_restart_goes_into_the_loaded_form() {
        let _pending = super::PENDING_PHOTO_TEST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let store = stored();
        *PENDING_PHOTO.lock().unwrap() = Some("file:///data/profile_photo_2.jpg".into());
        let mut profile = Profile::default();
        profile.take_pending_photo();
        assert!(PENDING_PHOTO.lock().unwrap().is_some(), "waits for the form");
        profile.load(store.profile_entity());
        profile.take_pending_photo();
        assert_eq!(profile.form.photo_uri.as_deref(), Some("file:///data/profile_photo_2.jpg"));
        assert!(PENDING_PHOTO.lock().unwrap().is_none(), "taken once");
    }

    /// No profile yet is a form to fill in, not a failure.
    #[test]
    fn no_profile_yet_is_an_empty_form() {
        ferrotwin::i18n::install(crate::CATALOG);
        let mut profile = Profile::default();
        profile.load(Ok(None));
        assert!(profile.loaded && !profile.load_failed && profile.can_save());
        assert_eq!(profile.form.dominant_hand, "unknown");
    }

    /// While a save runs, Save says so and a second tap starts nothing.
    #[test]
    fn a_save_running_takes_no_second_tap() {
        let store = stored();
        let mut profile = Profile::default();
        profile.load(store.profile_entity());
        assert!(says(&profile.save_words(), "profile:save"));
        let _first = profile.start_save().expect("saves");
        assert!(profile.saving && !profile.can_save());
        assert!(says(&profile.save_words(), "profile:saving"));
        assert!(profile.start_save().is_none(), "the second tap");
    }

    /// A failed write comes back as the store's error, for save_failed and the alert.
    #[test]
    fn a_failed_write_is_an_error() {
        let mut profile = Profile::default();
        profile.load(Ok(Some(ProfileEntity { name: "Margaret".into(), ..Default::default() })));
        let write = profile.start_save().expect("saves");
        assert!(write(&Store::failed(StoreError::Closed)).is_err());
    }

    /// Only a cancel is silent: the picker failing and the photo not being kept (a full disk) are
    /// failures the screen shows, each with its own error type.
    #[test]
    fn photo_failures_are_said() {
        use ferrotwin_photos::Photo;
        let picked = || Photo::Picked { path: "/tmp/cropped.jpg".into() };
        assert_eq!(kept(Photo::Cancelled, |_| panic!("nothing to keep")), Kept::Nothing);
        assert_eq!(kept(Photo::Failed, |_| panic!("nothing to keep")), Kept::Failed("PickerFailed"));
        assert_eq!(kept(picked(), |_| None), Kept::Failed("IoError"));
        assert_eq!(kept(picked(), |_| Some("file:///x.jpg".into())), Kept::Photo("file:///x.jpg".into()));
    }
}
