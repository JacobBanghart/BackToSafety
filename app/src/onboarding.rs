//! Onboarding (at d494e28, the native app's android/app/.../onboarding/): welcome, the person's name, a photo, appearance,
//! a first contact, done. Each step marks itself complete in the store, as nijii's do.

use nijii_core::store::{ContactEntity, ProfileEntity, StoreError};
use nijii_core::Store;

use serde_json::json;

use crate::analytics::{self, Event};
use crate::store;
use ferrotwin::t;

/// Deleting everything: the steps' models are the process's, so they forget what was typed and
/// onboarding starts again empty, as nijii's steps (their state in `remember`) do.
pub(crate) fn forget() {
    WelcomeModel::shared().update(|s| *s = Welcome::default());
    NameModel::shared().update(|s| *s = Name::default());
    PhotoModel::shared().update(|s| *s = Photo::default());
    AppearanceModel::shared().update(|s| *s = Appearance::default());
    ContactModel::shared().update(|s| *s = Contact::default());
}

ferrotwin::screen! {
    /// The first step (WelcomeScreen.kt): what the app does, the theme, Get Started.
    pub struct Welcome {
        theme: String,
        /// The content has scrolled: the scroll hint goes.
        scrolled: bool,
    }

    impl Welcome {
        fn appeared(&mut self) {
            self.theme = store().setting(Store::THEME_PREFERENCE).ok().flatten().unwrap_or_else(|| "system".into());
        }

        fn is_theme(&self, theme: &str) -> bool { self.theme == theme }

        fn choose_light(&mut self) { self.choose("light"); }
        fn choose_dark(&mut self) { self.choose("dark"); }
        fn choose_system(&mut self) { self.choose("system"); }

        fn choose(&mut self, theme: &str) {
            analytics::track(Event::SettingsThemeChanged, json!({ "theme": theme, "source": "onboarding_welcome" }));
            let _ = store().put_setting(Store::THEME_PREFERENCE, theme);
            self.theme = theme.into();
            crate::apply_theme(theme);
        }

        fn get_started(&mut self) {
            analytics::step(true, "welcome");
            let _ = store().complete_step("welcome");
            ferrotwin::navigation::push(Name::ROUTE);
        }
    }

    component Feature(symbol, heading, words) {
        Row(look: card, gap: lg, align: top, padding: lg) {
            Icon(symbol, size: 22, color: primary_text, decorative: true, frame: 44, radius: round,
                 background: icon_container)
            Column(gap: xs, fill: true) {
                Text(heading, style: body_bold, color: text)
                Text(words, color: text_secondary)
            }
        }
    }

    // A theme choice: a radio-like tile, its fill and a 2 point tint edge saying it's chosen.
    component ThemeChoice(symbol, name, tag, chosen, tap) {
        Row(gap: sm, justify: center, action: tap, id: tag, checked: chosen, radius: radius_lg,
            background: if chosen { primary_light } else { option_bg }, border: if chosen { tint } else { clear },
            border_width: 2, padding: md) {
            Icon(symbol, size: 20, color: if chosen { primary_text } else { text_secondary }, decorative: true)
            Text(name, style: body_large, weight: if chosen { semibold } else { medium },
                 color: if chosen { primary_text } else { text }, lines: 1)
        }
    }

    view(on_enter: appeared) {
        Column(background: background) {
            // xl at the sides, xxxl on top (xl + 24).
            Scroll(gap: 0, padding: xl, background: background, scrolled: scrolled, padding_top: xxxl,
                   padding_bottom: 48) {
                Column(align: center, fill: true, margin_bottom: xxl) {
                    Image(asset: "logo_full.webp", decorative: true, size: 180, margin_bottom: xl)
                    Text(t("onboarding:welcome.title"), style: welcome_title, color: text, align: center,
                         margin_bottom: lg)
                    Text(t("onboarding:welcome.description"), style: body_large, color: text_secondary, align: center)
                }
                Column(gap: lg, margin_bottom: xxl) {
                    Feature(symbol: "clock.fill", heading: t("onboarding:welcome.features.timer.title"),
                            words: t("onboarding:welcome.features.timer.description"))
                    Feature(symbol: "doc.text.fill", heading: t("onboarding:welcome.features.readout.title"),
                            words: t("onboarding:welcome.features.readout.description"))
                    Feature(symbol: "lock.fill", heading: t("onboarding:welcome.features.privacy.title"),
                            words: t("onboarding:welcome.features.privacy.description"))
                }
                Text(t("onboarding:welcome.themeLabel"), style: caption, color: text_secondary, weight: semibold,
                     upper: true, tracking: 1, margin_bottom: md)
                Row(gap: md) {
                    ThemeChoice(symbol: "sun.max.fill", name: t("onboarding:welcome.themeOptions.light"),
                                tag: "onboarding-welcome-theme-light", chosen: self.is_theme("light"), tap: choose_light)
                    ThemeChoice(symbol: "moon.fill", name: t("onboarding:welcome.themeOptions.dark"),
                                tag: "onboarding-welcome-theme-dark", chosen: self.is_theme("dark"), tap: choose_dark)
                    ThemeChoice(symbol: "gearshape", name: t("onboarding:welcome.themeOptions.auto"),
                                tag: "onboarding-welcome-theme-system", chosen: self.is_theme("system"), tap: choose_system)
                }
            }
            // A rule above the footer: the content stops at a visible edge.
            Divider(color: border)
            // The privacy line a full lg under the button, at body size in ink: its own promise.
            Column(gap: lg, padding: lg) {
                Text(t("onboarding:welcome.getStarted"), style: body_large, weight: semibold, color: on_primary,
                     action: get_started, id: "onboarding-get-started", radius: radius_lg, background: primary,
                     padding_x: 0, padding_y: md, align: center, fill: true)
                Text(t("onboarding:welcome.privacy"), weight: medium, color: text, align: center)
            }
        }
    }
}

ferrotwin::screen! {
    /// Step 1 of 4 (NameScreen.kt): the person's name, and what they go by.
    pub struct Name {
        // What was typed comes back after the OS ends the app (#[saved], as the native steps'
        // rememberSaveable), on every step below too.
        #[saved]
        name: String,
        #[saved]
        nickname: String,
        /// What went wrong saving, under the fields (common:saveFailed).
        error: String,
    }

    impl Name {
        fn back(&mut self) {
            ferrotwin::navigation::back();
        }

        fn ready(&self) -> bool {
            !self.name.trim().is_empty()
        }

        fn typed(&mut self) {
            self.error.clear();
        }

        fn save(&mut self) {
            if !self.ready() {
                return;
            }
            match self.save_in(&store()) {
                Ok(()) => {
                    analytics::step(true, "profile_name");
                    ferrotwin::navigation::push(Photo::ROUTE);
                }
                Err(e) => analytics::save_failed("onboarding_name", "save", &e),
            }
        }

        /// The name and nickname into the profile, then the step done. A failure stays on the step
        /// and says so under the fields, as nijii's (P-18).
        fn save_in(&mut self, store: &Store) -> Result<(), StoreError> {
            let (name, nickname) = (self.name.trim().to_owned(), self.nickname.trim().to_owned());
            let saved = store
                .save_profile(|p| ProfileEntity { name, nickname: Some(nickname).filter(|n| !n.is_empty()), ..p })
                .and_then(|_| store.complete_step("profile_name"));
            self.error = if saved.is_err() { t!("common:saveFailed") } else { String::new() };
            saved
        }
    }

    view {
        OnboardingStep(heading: t("onboarding:name.title")) {
            dots { StepHeader(w1: 24, c1: primary, w2: 8, c2: border, w3: 8, c3: border, w4: 8, c4: border) }
            Text(t("onboarding:name.subtitle"), color: text_secondary, margin_bottom: xxl)
            Column(gap: xl) {
                Labeled(heading: t("onboarding:name.nameLabel")) {
                    TextField(name, placeholder: t("onboarding:name.namePlaceholder"), id: "onboarding-name-input",
                              style: input, background: input_background, border: input_border, radius: radius_lg,
                              height: 48, padding_x: lg, capitalize: words, on_change: typed)
                }
                Labeled(heading: t("onboarding:name.nicknameLabel")) {
                    Input(value: nickname, hint: t("onboarding:name.nicknamePlaceholder"), tag: "onboarding-name-nickname")
                    Text(t("onboarding:name.nicknameHint"), color: text_secondary)
                }
                if !error.is_empty() {
                    Text(error, color: error)
                }
            }
            footer {
                // bodyLarge, semibold: Name's is the one step whose button isn't the 18/24 of the others.
                Text(t("onboarding:name.continue"), style: body_large, weight: semibold,
                     color: if self.ready() { on_primary } else { primary_text }, action: save,
                     id: "onboarding-name-continue", radius: radius_lg,
                     background: if self.ready() { primary } else { primary_light }, padding_x: 0, padding_y: md,
                     align: center, fill: true)
            }
        }
    }
}

ferrotwin::screen! {
    /// Step 2 of 4 (PhotoScreen.kt): a recent photo, taken or chosen and cropped square.
    pub struct Photo {
        #[saved]
        photo: String,
        /// Continue or Skip is saving, or has saved and the next step is coming: another tap
        /// does nothing (a second tap pushed Appearance twice). Back here clears it.
        saving: bool,
    }

    impl Photo {
        pub(crate) fn entered(&mut self) {
            self.saving = false;
            // One picked before the OS ended the app (profile::picked_after_restart).
            if let Some(uri) = crate::profile::take_pending_photo() {
                self.photo = uri;
            }
        }

        fn back(&mut self) {
            ferrotwin::navigation::back();
        }

        fn take(&mut self) {
            analytics::event(Event::ProfilePhotoTaken);
            Self::pick(ferrotwin_photos::Source::Camera);
        }
        fn choose(&mut self) {
            analytics::event(Event::ProfilePhotoChosen);
            Self::pick(ferrotwin_photos::Source::Library);
        }
        /// A photo that failed leaves the step's photo as it was, and says so (P-20).
        fn pick(source: ferrotwin_photos::Source) {
            crate::profile::pick_photo(source, "onboarding_photo", || t!("onboarding:photo.saveFailed"), |uri| {
                PhotoModel::shared().update(|screen| screen.photo = uri);
            });
        }
        fn ready(&self) -> bool {
            !self.photo.is_empty() && !self.saving
        }
        fn continue_words(&self) -> String {
            if self.saving { t!("common:saving") } else { t!("onboarding:photo.continue") }
        }

        fn skip(&mut self) {
            if self.saving {
                return;
            }
            self.saving = true;
            let skipped = store().complete_step("profile_photo");
            self.done(false, "skip", skipped);
        }

        /// Saves the photo to the profile, then on to Appearance.
        fn keep(&mut self) {
            if !self.ready() {
                return;
            }
            self.saving = true;
            let kept = self.keep_in(&store());
            self.done(true, "save", kept);
        }

        fn keep_in(&self, store: &Store) -> Result<(), StoreError> {
            let photo = self.photo.clone();
            store
                .save_profile(|p| ProfileEntity { photo_uri: Some(photo), ..p })
                .and_then(|_| store.complete_step("profile_photo"))
        }

        /// On to Appearance; a failed save or skip stays on the step (the photo kept, to retry),
        /// alerts and reports save_failed, as nijii's (ac0f6df, P-19).
        fn done(&mut self, completed: bool, action: &str, result: Result<(), StoreError>) {
            match result {
                Ok(()) => {
                    analytics::step(completed, "profile_photo");
                    ferrotwin::navigation::push(Appearance::ROUTE);
                }
                Err(e) => {
                    self.saving = false;
                    analytics::save_failed("onboarding_photo", action, &e);
                    ferrotwin::dialog::alert(&t!("common:error"), &t!("common:saveFailed"), &t!("common:ok"));
                }
            }
        }
    }

    // An outlined button in the primary ink: 14 above and below inside the 1 point edge.
    component OutlineButton(words, tag, tap) {
        Text(words, style: body_bold, color: primary_text, action: tap, id: tag, radius: radius_lg,
             border: primary_text, padding_x: 0, padding_y: 15, align: center, fill: true)
    }

    view(on_enter: entered) {
        OnboardingStep(heading: t("onboarding:photo.title")) {
            dots { StepHeader(w1: 8, c1: primary, w2: 24, c2: primary, w3: 8, c3: border, w4: 8, c4: border) }
            Text(t("onboarding:photo.subtitle"), color: text_secondary, margin_bottom: xl)
            Row(gap: 0, justify: center, margin_bottom: xl) {
                if !photo.is_empty() {
                    Photo(photo, size: 200, shape: circle, id: "onboarding-photo-preview", decorative: true)
                }
                if photo.is_empty() {
                    // An empty slot: a tinted fill and a dashed tint outline, as on Edit Profile.
                    Column(gap: sm, align: center, frame: 200, radius: round, background: primary_light, border: tint,
                           border_width: 2, border_style: dashed) {
                        Icon("camera.fill", size: 44, color: primary_text, decorative: true, margin_top: xs)
                        Text(t("onboarding:photo.noPhoto"), color: text_secondary)
                    }
                }
            }
            Column(gap: md, margin_bottom: xl) {
                OutlineButton(words: t("onboarding:photo.takePhoto"), tag: "onboarding-photo-take", tap: take)
                OutlineButton(words: t("onboarding:photo.chooseLibrary"), tag: "onboarding-photo-library", tap: choose)
            }
            Text(t("onboarding:photo.tip"), style: note, color: text_secondary, italic: true, align: center, fill: true)
            footer {
                SkipButton(words: t("onboarding:photo.skip"), tag: "onboarding-photo-skip", tap: skip)
                PrimaryButton(words: continue_words, tag: "onboarding-photo-continue", tap: keep, ready: self.ready())
            }
        }
    }
}

ferrotwin::screen! {
    /// Step 3 of 4 (AppearanceScreen.kt): what they look like. Height and weight are formatted
    /// as they're typed, by nijii's core.
    pub struct Appearance {
        #[saved]
        height: String,
        #[saved]
        weight: String,
        #[saved]
        hair: String,
        #[saved]
        eyes: String,
        #[saved]
        marks: String,
    }

    impl Appearance {
        fn back(&mut self) {
            ferrotwin::navigation::back();
        }

        fn format_height(&mut self) {
            self.height = nijii_core::formatters::format_height_input(&self.height);
        }

        fn format_weight(&mut self) {
            self.weight = nijii_core::formatters::format_weight_input(&self.weight);
        }

        fn skip(&mut self) {
            analytics::step(false, "profile_appearance");
            let _ = store().complete_step("profile_appearance");
            ferrotwin::navigation::push(Contact::ROUTE);
        }

        fn save(&mut self) {
            let some = |s: &str| Some(s.trim().to_owned()).filter(|s| !s.is_empty());
            let (height, weight, hair, eyes, marks) =
                (some(&self.height), some(&self.weight), some(&self.hair), some(&self.eyes), some(&self.marks));
            let store = store();
            let _ = store.save_profile(|p| ProfileEntity {
                height,
                weight,
                hair_color: hair,
                eye_color: eyes,
                identifying_marks: marks,
                ..p
            });
            let _ = store.complete_step("profile_appearance");
            drop(store);
            analytics::step(true, "profile_appearance");
            ferrotwin::navigation::push(Contact::ROUTE);
        }
    }

    view {
        OnboardingStep(heading: t("onboarding:appearance.title")) {
            dots { StepHeader(w1: 8, c1: primary, w2: 8, c2: primary, w3: 24, c3: primary, w4: 8, c4: border) }
            Text(t("onboarding:appearance.subtitle"), color: text_secondary_dim, margin_bottom: xxl)
            Column(gap: 20) {
                Row(gap: md, align: top) {
                    Labeled(heading: t("onboarding:appearance.heightLabel")) {
                        SmallInput(value: height, hint: t("onboarding:appearance.heightPlaceholder"),
                                   tag: "onboarding-appearance-height", keyboard: number, on_change: format_height)
                    }
                    Labeled(heading: t("onboarding:appearance.weightLabel")) {
                        SmallInput(value: weight, hint: t("onboarding:appearance.weightPlaceholder"),
                                   tag: "onboarding-appearance-weight", keyboard: number, on_change: format_weight)
                    }
                }
                Row(gap: md, align: top) {
                    Labeled(heading: t("onboarding:appearance.hairLabel")) {
                        SmallInput(value: hair, hint: t("onboarding:appearance.hairPlaceholder"),
                                   tag: "onboarding-appearance-hair")
                    }
                    Labeled(heading: t("onboarding:appearance.eyeLabel")) {
                        SmallInput(value: eyes, hint: t("onboarding:appearance.eyePlaceholder"),
                                   tag: "onboarding-appearance-eyes")
                    }
                }
                Labeled(heading: t("onboarding:appearance.marksLabel")) {
                    TextField(marks, placeholder: t("onboarding:appearance.marksPlaceholder"),
                              id: "onboarding-appearance-marks", style: input_small,
                              background: input_background, border: input_border, radius: radius_lg,
                              padding_x: lg, lines: 4)
                }
            }
            footer {
                SkipButton(words: t("onboarding:appearance.skip"), tag: "onboarding-appearance-skip", tap: skip)
                PrimaryButton(words: t("onboarding:appearance.continue"), tag: "onboarding-appearance-continue", tap: save,
                              ready: true)
            }
        }
    }
}

ferrotwin::screen! {
    /// Step 4 of 4 (ContactScreen.kt): the first emergency contact, the primary caregiver.
    pub struct Contact {
        #[saved]
        name: String,
        #[saved]
        phone: String,
        #[saved]
        relationship: String,
        error: String,
        /// The contact this step saved: Back from the next step and Continue again, or a retry
        /// after the step failed to complete, updates it rather than adding a second (P-21).
        /// Kept with the rest, or a new process would add the contact again.
        #[saved]
        saved_id: Option<i64>,
        /// A save is running or done and the next step is coming: another tap does nothing.
        saving: bool,
    }

    impl Contact {
        fn entered(&mut self) {
            self.saving = false;
        }

        fn back(&mut self) {
            ferrotwin::navigation::back();
        }

        fn format_phone(&mut self) {
            self.phone = nijii_core::phone::format_phone_input(&self.phone);
            self.error.clear();
        }

        fn typed(&mut self) {
            self.error.clear();
        }

        fn complete(&self) -> bool {
            !self.name.trim().is_empty() && !self.phone.trim().is_empty()
        }

        fn skip(&mut self) {
            analytics::step(false, "emergency_contact");
            let _ = store().complete_step("emergency_contact");
            ferrotwin::navigation::push(Complete::ROUTE);
        }

        fn save(&mut self) {
            if self.saving {
                return;
            }
            self.saving = true;
            match self.save_in(&store()) {
                Ok(true) => {
                    analytics::step(true, "emergency_contact");
                    ferrotwin::navigation::push(Complete::ROUTE);
                }
                Ok(false) => self.saving = false,
                Err(e) => {
                    self.saving = false;
                    analytics::save_failed("onboarding_contact", "save", &e);
                }
            }
        }

        /// Checks the form, then saves the contact and completes the step: Ok(false) when the form
        /// says what's missing (both fields; a number of 3 digits or more, as nijii's b357f4b, and
        /// no more than a real number has, #31), an error under the fields when the store fails.
        fn save_in(&mut self, store: &Store) -> Result<bool, StoreError> {
            if !self.complete() {
                self.error = t!("onboarding:contact.required");
                return Ok(false);
            }
            if !nijii_core::phone::is_usable_phone(&self.phone) {
                self.error = t!("onboarding:contact.phoneInvalid");
                return Ok(false);
            }
            let contact = ContactEntity {
                id: self.saved_id.unwrap_or_default(),
                name: self.name.trim().to_owned(),
                phone: self.phone.trim().to_owned(),
                relationship: Some(self.relationship.trim().to_owned()).filter(|r| !r.is_empty()),
                role: Some("primary_caregiver".into()),
                notify_on_emergency: true,
                share_medical_info: true,
                ..Default::default()
            };
            let saved = match self.saved_id {
                Some(_) => store.update_contact(&contact),
                None => store.add_contact(contact, None).map(|id| self.saved_id = Some(id)),
            }
            .and_then(|_| store.complete_step("emergency_contact"));
            match saved {
                Ok(()) => {
                    self.error.clear();
                    Ok(true)
                }
                Err(e) => {
                    self.error = t!("common:saveFailed");
                    Err(e)
                }
            }
        }
    }

    view(on_enter: entered) {
        OnboardingStep(heading: t("onboarding:contact.title")) {
            dots { StepHeader(w1: 8, c1: primary, w2: 8, c2: primary, w3: 8, c3: primary, w4: 24, c4: primary) }
            Text(t("onboarding:contact.subtitle"), color: text_secondary, margin_bottom: xxl)
            Column(gap: 20) {
                Labeled(heading: t("onboarding:contact.nameLabel")) {
                    SmallInput(value: name, hint: t("onboarding:contact.namePlaceholder"), tag: "onboarding-contact-name",
                               capitalize: words, on_change: typed)
                }
                Labeled(heading: t("onboarding:contact.phoneLabel")) {
                    SmallInput(value: phone, hint: t("onboarding:contact.phonePlaceholder"), tag: "onboarding-contact-phone",
                               keyboard: phone, on_change: format_phone)
                }
                Labeled(heading: t("onboarding:contact.relationshipLabel")) {
                    SmallInput(value: relationship, hint: t("onboarding:contact.relationshipPlaceholder"),
                               tag: "onboarding-contact-relationship", capitalize: words)
                }
                if !error.is_empty() {
                    Text(error, style: note, color: error)
                }
            }
            Column(gap: 0, radius: radius_lg, background: primary_light, padding: lg, margin_top: xl) {
                Text(t("onboarding:contact.infoBox.title"), style: body_bold, color: text, margin_bottom: sm)
                Text(t("onboarding:contact.infoBox.body"), style: info, color: text_secondary)
            }
            footer {
                SkipButton(words: t("onboarding:contact.skip"), tag: "onboarding-contact-skip", tap: skip)
                // Pale until both are there, but still tappable: a tap says what's missing.
                PrimaryButton(words: t("onboarding:contact.continue"), tag: "onboarding-contact-continue", tap: save,
                              ready: self.complete())
            }
        }
    }
}

ferrotwin::screen! {
    /// The end (CompleteScreen.kt): what to add later, and home.
    pub struct Complete {}

    impl Complete {
        fn go_home(&mut self) {
            analytics::step(true, "complete");
            analytics::event(Event::OnboardingCompleted);
            analytics::screen("home", json!({ "source": "onboarding" }));
            let _ = store().complete_step("complete");
            // No way back into onboarding.
            ferrotwin::navigation::reset(crate::home::Home::ROUTE);
        }
    }

    component NextStep(words) {
        Row(gap: 0) {
            Divider(color: border, thickness: 3)
            Text(words, style: body_bold, color: text_secondary, margin: sm, fill: true)
        }
    }

    view {
        Column(background: background) {
            Scroll(gap: 0, padding_x: xl, padding_y: 0, background: background, padding_top: 60) {
                Column(align: center, fill: true, padding_bottom: xxl) {
                    Text(t("onboarding:complete.icon"), style: icon_large, color: on_status, frame: 100,
                         radius: round, background: success, margin_bottom: xxl)
                    Text(t("onboarding:complete.title"), style: display, color: text, align: center, margin_bottom: lg)
                    Text(t("onboarding:complete.description"), color: text_secondary, align: center)
                }
                Column(gap: sm) {
                    Text(t("onboarding:complete.addMoreLater"), style: title, color: text, margin_bottom: sm)
                    NextStep(words: t("onboarding:complete.nextSteps.details"))
                    NextStep(words: t("onboarding:complete.nextSteps.deescalation"))
                    NextStep(words: t("onboarding:complete.nextSteps.destinations"))
                    NextStep(words: t("onboarding:complete.nextSteps.contacts"))
                    NextStep(words: t("onboarding:complete.nextSteps.checklist"))
                }
            }
            // xl around, xxl below.
            PrimaryButton(words: t("onboarding:complete.goHome"), tag: "onboarding-complete-home", tap: go_home,
                          ready: true, padding_y: lg, margin: xl, margin_bottom: xxl)
        }
    }
}

#[cfg(test)]
mod tests {
    use nijii_core::store::StoreError;
    use nijii_core::Store;

    use super::{Contact, Name, Photo};
    use crate::components::says;

    fn store() -> Store {
        ferrotwin::i18n::install(crate::CATALOG);
        Store::open_in_memory().unwrap()
    }

    fn broken() -> Store {
        ferrotwin::i18n::install(crate::CATALOG);
        Store::failed(StoreError::Closed)
    }

    /// A failed save stays on Name and says so under the fields; the next try clears it.
    #[test]
    fn a_failed_name_save_says_so() {
        let mut name = Name { name: " Margaret Smith ".into(), ..Default::default() };
        assert!(name.save_in(&broken()).is_err());
        assert!(says(&name.error, "common:saveFailed"), "{}", name.error);

        let store = store();
        name.save_in(&store).unwrap();
        assert!(name.error.is_empty());
        assert_eq!(store.profile_entity().unwrap().unwrap().name, "Margaret Smith");
    }

    /// A photo picked as the OS ended the app during onboarding shows on the photo step when
    /// it's next entered.
    #[test]
    fn a_photo_picked_across_a_restart_shows_on_the_step() {
        let _pending = crate::profile::PENDING_PHOTO_TEST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        crate::profile::set_pending_photo_for_test("file:///data/profile_photo_3.jpg");
        let mut photo = Photo::default();
        photo.entered();
        assert_eq!(photo.photo, "file:///data/profile_photo_3.jpg");
        assert!(photo.ready());
    }

    /// A failed photo save keeps the photo picked, to try again; while a save or skip runs, Continue
    /// isn't ready and Skip does nothing.
    #[test]
    fn a_failed_photo_save_keeps_the_photo() {
        let _pending = crate::profile::PENDING_PHOTO_TEST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut photo = Photo { photo: "file:///data/profile_photo_1.jpg".into(), ..Default::default() };
        assert!(photo.ready());
        assert!(photo.keep_in(&broken()).is_err());
        assert_eq!(photo.photo, "file:///data/profile_photo_1.jpg");

        photo.saving = true;
        assert!(!photo.ready(), "a second Continue");
        assert!(says(&photo.continue_words(), "common:saving"));
        photo.skip();
        assert!(photo.saving, "a Skip while saving starts nothing");
        photo.entered();
        assert!(photo.ready(), "back on the step");
        assert_eq!(photo.photo, "file:///data/profile_photo_1.jpg", "nothing pending: the step's own photo");

        let store = store();
        photo.keep_in(&store).unwrap();
        assert_eq!(store.profile_entity().unwrap().unwrap().photo_uri.as_deref(), Some("file:///data/profile_photo_1.jpg"));
    }

    /// Fewer than three digits is no number to call or text: said, nothing saved (b357f4b).
    #[test]
    fn a_contact_needs_a_usable_number() {
        let store = store();
        let mut contact = Contact { name: "John".into(), phone: "55".into(), ..Default::default() };
        assert_eq!(contact.save_in(&store).unwrap(), false);
        assert!(says(&contact.error, "onboarding:contact.phoneInvalid"), "{}", contact.error);
        let mut empty = Contact { name: "John".into(), ..Default::default() };
        assert_eq!(empty.save_in(&store).unwrap(), false);
        assert!(says(&empty.error, "onboarding:contact.required"), "{}", empty.error);
        assert!(store.contacts().unwrap().is_empty());
    }

    /// More than 15 digits is no real number (E.164): Continue says so and saves nothing, and
    /// every digit typed stays to be corrected (#31).
    #[test]
    fn a_contact_number_too_long_to_be_real_is_refused() {
        let store = store();
        let mut contact = Contact { name: "John".into(), phone: "5".repeat(24), ..Default::default() };
        contact.format_phone();
        assert_eq!(contact.phone, "5".repeat(24), "no digit dropped");
        assert_eq!(contact.save_in(&store).unwrap(), false);
        assert!(says(&contact.error, "onboarding:contact.phoneInvalid"), "{}", contact.error);
        assert!(store.contacts().unwrap().is_empty());

        contact.phone = "5".repeat(15);
        assert_eq!(contact.save_in(&store).unwrap(), true, "15 digits");
    }

    /// Continue again (back from the next step, or after the step failed to complete) updates the
    /// contact it saved; it never adds a second.
    #[test]
    fn a_contact_is_saved_once() {
        let store = store();
        let mut contact = Contact { name: "John".into(), phone: "(555) 123-4567".into(), ..Default::default() };

        store.execute_sql("ALTER TABLE onboarding RENAME TO onboarding_gone").unwrap();
        assert!(contact.save_in(&store).is_err(), "the step didn't complete");
        assert!(says(&contact.error, "common:saveFailed"), "{}", contact.error);
        store.execute_sql("ALTER TABLE onboarding_gone RENAME TO onboarding").unwrap();

        assert_eq!(contact.save_in(&store).unwrap(), true, "the retry");
        contact.name = "John Smith".into();
        assert_eq!(contact.save_in(&store).unwrap(), true, "back, then Continue");
        let saved = store.contacts().unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!((saved[0].name.as_str(), saved[0].role.as_deref()), ("John Smith", Some("primary_caregiver")));
    }
}
