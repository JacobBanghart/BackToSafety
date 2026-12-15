//! Settings (at d494e28, the native app's android/app/.../settings/SettingsScreen.kt): the theme, deleting everything, and
//! about the app.

use nijii_core::Store;

use serde_json::json;

use crate::analytics::{self, Event};
use crate::store;
use ferrotwin::t;

/// Quick taps on the version that unlock developer mode, each within this long of the last.
const TAPS_TO_UNLOCK: i32 = 7;
const TAP_WINDOW_MS: i64 = 1000;

ferrotwin::screen! {
    pub struct Settings {
        theme: String,
        device_id: String,
        dev_mode: bool,
        version_taps: i32,
        last_tap_ms: i64,
        deleting: bool,
        language: String,
        exact_alarms_off: bool,
    }

    impl Settings {
        fn appeared(&mut self) {
            let store = store();
            self.theme = store.setting(Store::THEME_PREFERENCE).ok().flatten().unwrap_or_else(|| "system".into());
            self.device_id = store.device_id().unwrap_or_else(|_| "—".into());
            self.language = ferrotwin::i18n::language();
        }

        /// Each time Settings shows, so coming back from the system's page is enough.
        fn check_exact_alarms(&mut self) {
            self.exact_alarms_off = ferrotwin_notifications::exact_alarms() == Some(false);
        }
        fn allow_exact_alarms(&mut self) {
            ferrotwin_notifications::open_exact_alarm_settings();
        }

        fn back(&mut self) {
            ferrotwin::navigation::back();
        }

        fn choose_system(&mut self) { self.choose("system"); }
        fn choose_light(&mut self) { self.choose("light"); }
        fn choose_dark(&mut self) { self.choose("dark"); }

        fn choose(&mut self, theme: &str) {
            analytics::track(Event::SettingsThemeChanged, json!({ "theme": theme }));
            let _ = store().put_setting(Store::THEME_PREFERENCE, theme);
            self.theme = theme.into();
            crate::apply_theme(theme);
        }

        /// Confirms, then deletes everything and starts onboarding again.
        fn delete_account(&mut self) {
            if self.deleting {
                return;
            }
            ferrotwin::dialog::confirm(
                &t!("settings:deleteAccountModal.title"),
                &t!("settings:deleteAccountModal.message"),
                &t!("settings:deleteAccountModal.cancel"),
                &t!("settings:deleteAccountModal.confirm"),
                true,
                || SettingsModel::shared().update(|settings| settings.delete_everything()),
            );
        }

        pub(crate) fn delete_everything(&mut self) {
            self.deleting = true;
            let deleted = store().clear_all_data();
            self.deleting = false;
            match deleted {
                Ok(()) => {
                    // A search running under this: nothing of it may go off now.
                    crate::emergency::search_over();
                    crate::emergency::EmergencyModel::shared().update(|e| e.forget());
                    crate::onboarding::forget();
                    analytics::event(Event::SettingsAccountDeleted);
                    // The deleted device ID is no longer who this is: what follows starts from
                    // a fresh anonymous identity (after the queue, this event included, is sent).
                    nijii_core::analytics::Analytics::reset();
                    ferrotwin::navigation::reset(crate::onboarding::Welcome::ROUTE);
                }
                Err(e) => {
                    analytics::save_failed("settings", "delete_account", &e);
                    ferrotwin::dialog::alert(&t!("common:error"), &t!("settings:deleteAccountError"), &t!("common:ok"));
                }
            }
        }
        fn delete_words(&self) -> String {
            if self.deleting { t!("settings:sections.deleteAccount.deletingButton") } else { t!("settings:sections.deleteAccount.button") }
        }

        /// Copies the ID and says so.
        fn copy_device_id(&mut self) {
            if self.device_id != "—" && ferrotwin::clipboard::copy(&self.device_id) {
                ferrotwin::dialog::alert(&t!("common:copied"), &t!("settings:deviceIdCopied"), &t!("common:ok"));
            }
        }

        /// Seven quick taps (each within a second of the last) unlock developer mode.
        fn version_tapped(&mut self) {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
            self.version_taps = if now - self.last_tap_ms > TAP_WINDOW_MS { 1 } else { self.version_taps + 1 };
            self.last_tap_ms = now;
            if self.version_taps >= TAPS_TO_UNLOCK && !self.dev_mode {
                self.dev_mode = true;
                analytics::event(Event::SettingsDevModeUnlocked);
                ferrotwin::dialog::alert(&t!("settings:devModeAlert.title"), &t!("settings:devModeAlert.message"), &t!("common:ok"));
            }
        }

        fn choose_english(&mut self) { self.choose_language("en"); }
        fn choose_spanish(&mut self) { self.choose_language("es"); }
        fn choose_language(&mut self, language: &str) {
            analytics::track(Event::SettingsLanguageChanged, json!({ "language": language }));
            // The OS's per-app language where there is one (Android 13 and up): its Settings
            // show it, and it lasts.
            ferrotwin::i18n::set_language(Some(language));
            self.language = language.into();
        }

        fn version(&self) -> String {
            let version = installed_version();
            if self.dev_mode { version + &t!("settings:sections.about.devSuffix") } else { version }
        }

        /// The ID shortened to one line ("0e43f605…90b9"): the whole UUID wrapped mid-string at
        /// large text, and support needs it pasted, not read out. The copy is the whole ID.
        fn short_device_id(&self) -> String {
            nijii_core::formatters::abbreviate_id(&self.device_id, 8, 4)
        }
        fn device_id_label(&self) -> String {
            format!("{}, {}, {}", t!("settings:sections.about.deviceId"), self.short_device_id(), t!("settings:sections.about.copyDeviceId"))
        }

        /// The support details' values are words from the catalog, not raw keys.
        fn platform_words(&self) -> String {
            if cfg!(target_os = "ios") { t!("settings:sections.about.platformIos") } else { t!("settings:sections.about.platformAndroid") }
        }
        fn theme_words(&self) -> String {
            if ferrotwin::platform::dark_mode() { t!("settings:themeOptions.dark") } else { t!("settings:themeOptions.light") }
        }
        fn schema(&self) -> String {
            nijii_core::store::DATABASE_VERSION.to_string()
        }
    }

    // A theme or language choice: a 2 dp edge, tint and primary_light when chosen; the symbol
    // and the words in primary_text then (tint on primary_light is under 4.5:1).
    component ThemeOption(symbol, name, tag, chosen, tap) {
        Card(action: tap, id: tag, background: if chosen { primary_light } else { clear },
             border: if chosen { tint } else { border }, border_width: 2, padding_x: 0, padding_y: lg, gap: xs,
             align: center, fill: true) {
            Icon(symbol, size: 24, color: if chosen { primary_text } else { text_secondary }, decorative: true)
            Text(name, style: option, color: if chosen { primary_text } else { text }, weight: if chosen { semibold } else { regular })
        }
    }

    // Option without a symbol (the developer tools' languages).
    component LanguageOption(name, tag, chosen, tap) {
        Text(name, look: card, style: option, color: if chosen { primary_text } else { text },
             weight: if chosen { semibold } else { regular }, action: tap, id: tag,
             background: if chosen { primary_light } else { clear }, border: if chosen { tint } else { border },
             border_width: 2, padding_x: 0, padding_y: lg, align: center, fill: true)
    }

    // AppCard: lg inside its 1 dp border (17 here), its header and what it's about over what
    // it's given.
    component SettingsCard(symbol, symbol_color, heading, words) {
        Card(padding: 17) {
            SectionHeader(symbol: symbol, symbol_color: symbol_color, heading: heading)
            Text(words, color: text_secondary, margin_bottom: lg)
            children
        }
    }

    // A support detail: label and value on one line at 14, no rule, the labels a 120 column so
    // each value reads with its label; 40 tall.
    component DetailRow(heading, value) {
        Row(gap: sm, padding_y: 10) {
            Text(heading, style: label, weight: medium, tracking: 0, color: text_secondary, min_width: 120)
            Text(value, style: label, tracking: 0, color: text, lines: 1, fill: true)
        }
    }

    view(on_enter: appeared, on_resume: check_exact_alarms) {
        Column(background: background) {
            ScreenHeader(heading: t("settings:screenTitle"), tag: "settings-title", back_tag: "settings-back")
            // The 16 margin of every other screen; the cards lg apart, and each md over its own.
            Scroll(gap: 0, padding: lg, background: background, padding_bottom: xxl) {
                SettingsCard(symbol: "paintbrush.fill", symbol_color: text,
                             heading: t("settings:sections.appearance.title"),
                             words: t("settings:sections.appearance.description"), margin_bottom: 28) {
                    Row(gap: md) {
                        // ferrotwin maps no phone outline (native: iphone); a gear says "the device's
                        // setting" until it does.
                        ThemeOption(symbol: "gearshape", name: t("settings:themeOptions.system"), tag: "settings-theme-system",
                                    chosen: theme == "system", tap: choose_system)
                        ThemeOption(symbol: "sun.max.fill", name: t("settings:themeOptions.light"), tag: "settings-theme-light",
                                    chosen: theme == "light", tap: choose_light)
                        ThemeOption(symbol: "moon.fill", name: t("settings:themeOptions.dark"), tag: "settings-theme-dark",
                                    chosen: theme == "dark", tap: choose_dark)
                    }
                }
                if exact_alarms_off {
                    SettingsCard(symbol: "bell", symbol_color: text, heading: t("settings:sections.alerts.title"),
                                 words: t("settings:sections.alerts.description"), margin_bottom: 28) {
                        Button(t("common:openSettings"), action: allow_exact_alarms, id: "settings-allow-alarms")
                    }
                }
                if dev_mode {
                    SettingsCard(symbol: "wrench.fill", symbol_color: text,
                                 heading: t("settings:sections.devTools.title"),
                                 words: t("settings:sections.devTools.description"), margin_bottom: 28) {
                        SectionHeader(symbol: "globe", symbol_color: text, heading: t("settings:languageSection.title"))
                        Text(t("settings:languageSection.description"), color: text_secondary, margin_bottom: lg)
                        Row(gap: md) {
                            LanguageOption(name: "English", tag: "settings-language-en", chosen: language == "en", tap: choose_english)
                            LanguageOption(name: "Español", tag: "settings-language-es", chosen: language == "es", tap: choose_spanish)
                        }
                    }
                }
                Card(padding: 17, margin_bottom: 28) {
                    Text(t("settings:sections.about.title"), style: subtitle, color: text)
                    // The app's label (ferrotwin.toml `name`, the same key).
                    ListItem(heading: t("settings:sections.about.app"), value: t("home:appTitle"))
                    // The last row: no rule under it.
                    Column(action: version_tapped, id: "settings-version", padding_y: sm, fill: true) {
                        Text(t("settings:sections.about.version"), style: caption, color: text_secondary, margin_bottom: 2)
                        Text(version, color: text, id: "settings-version-value")
                    }
                }
                // Platform, theme and the device ID are for support, not for the caregiver: under
                // About, outside any card, small, one line each, so they read as secondary.
                Column(gap: 0, padding_x: 17, margin_bottom: lg) {
                    Text(t("settings:sections.about.diagnostics"), style: caption, weight: semibold, tracking: 0.8, upper: true,
                         color: text_secondary, margin_bottom: xs, heading: true)
                    DetailRow(heading: t("settings:sections.about.platform"), value: platform_words)
                    DetailRow(heading: t("settings:sections.about.theme"), value: theme_words)
                    if dev_mode {
                        DetailRow(heading: t("settings:sections.about.dbSchema"), value: schema)
                    }
                    // A 48 button, read with what it does.
                    Row(gap: sm, action: copy_device_id, id: "settings-device-id", label: device_id_label, padding_y: 14) {
                        Text(t("settings:sections.about.deviceId"), style: label, weight: medium, tracking: 0,
                             color: text_secondary, min_width: 120)
                        Text(short_device_id, style: label, tracking: 0, color: text, lines: 1, fill: true,
                             id: "settings-device-id-value")
                        Icon("doc.on.clipboard.fill", size: 18, color: primary_text, decorative: true)
                    }
                }
                // The danger zone sits last and is outlined, not a solid red block: deleting
                // everything is rare and final, so it shouldn't read as prominently as a routine
                // option. The rule sets it apart from the support details; the red wash and edge
                // carry the warning beyond the icon.
                Divider(color: border, margin_top: sm, margin_bottom: 24)
                Card(padding: 17, background: danger_card, border: danger_border) {
                    SectionHeader(symbol: "trash.fill", symbol_color: error, heading: t("settings:sections.deleteAccount.title"))
                    Text(t("settings:sections.deleteAccount.description"), color: text_secondary, margin_bottom: lg)
                    Row(gap: sm, justify: center, action: delete_account, id: "settings-delete-account",
                        radius: radius_lg, background: surface, border: error, border_width: 1.5, padding_x: 20,
                        padding_y: md, dimmed: deleting) {
                        Icon("trash.fill", size: 18, color: error, decorative: true)
                        Text(delete_words, style: body_bold, color: error)
                    }
                }
            }
        }
    }
}

/// The version and build the OS has for the installed app (what the stores and the release
/// workflow's stamp made it); before the runtime says (host tests), the ones built in from
/// ferrotwin.toml.
fn installed_version() -> String {
    let (version, build) = (ferrotwin::platform::app_version(), ferrotwin::platform::app_build());
    if version.is_empty() {
        version_label(env!("NIJII_APP_VERSION"), env!("NIJII_APP_BUILD"))
    } else {
        version_label(&version, &build)
    }
}

/// "1.3.3 (13)", or the version alone when the build says nothing more (an internal build, or a
/// build number equal to it), as nijii's versionLabel.
fn version_label(version: &str, build: &str) -> String {
    if version.starts_with("internal-") || build == version { version.to_owned() } else { format!("{version} ({build})") }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::{installed_version, version_label, SettingsModel, SettingsObserver};
    use crate::contacts::{ContactsModel, ContactsObserver};

    /// A store as the generated ones are: told the names, it reads them back from the model.
    #[derive(Default)]
    struct Store {
        model: Mutex<Option<Arc<SettingsModel>>>,
        told: Mutex<Vec<Vec<String>>>,
    }
    impl SettingsObserver for Store {
        fn changed(&self, names: Vec<String>) {
            if let Some(model) = self.model.lock().unwrap().clone() {
                let _ = model.version();
            }
            self.told.lock().unwrap().push(names);
        }
    }
    #[derive(Default)]
    struct Told(Mutex<Vec<Vec<String>>>);
    impl ContactsObserver for Told {
        fn changed(&self, names: Vec<String>) {
            self.0.lock().unwrap().push(names);
        }
    }

    /// Settings chooses a language in its own action: the other screens are told to re-read
    /// what they show (the count is words), and Settings only by its action's own change: told
    /// while its state is locked, a store that reads back would wait on itself.
    #[test]
    fn a_language_chosen_in_an_action_refreshes_every_screen() {
        // Spanish for a moment: no test reading English runs meanwhile.
        let _switching = crate::TEST_LANGUAGE.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        // A debuggable build offers every locale of the catalog.
        ferrotwin::platform::platform_started(std::env::temp_dir().display().to_string(), "en-US".into(), false, 0, true);
        ferrotwin::i18n::install(crate::CATALOG);
        let settings = SettingsModel::shared();
        let contacts = ContactsModel::shared();
        let store = Arc::new(Store::default());
        *store.model.lock().unwrap() = Some(settings.clone());
        settings.observe(store.clone());
        let told = Arc::new(Told::default());
        contacts.observe(told.clone());

        settings.choose_spanish();
        assert_eq!(ferrotwin::i18n::language(), "es");
        let contacts_told = told.0.lock().unwrap().clone();
        assert_eq!(contacts_told.len(), 1, "{contacts_told:?}");
        assert!(contacts_told[0].contains(&"t_common_n_contacts".to_string()), "{contacts_told:?}");
        let settings_told = store.told.lock().unwrap().clone();
        assert_eq!(settings_told.len(), 1, "only the action's own change: {settings_told:?}");
        assert!(settings_told[0].contains(&"language_is_es".to_string()), "{settings_told:?}");

        settings.choose_english();
        assert_eq!(ferrotwin::i18n::language(), "en");
    }

    /// Settings shows the version and build ferrotwin.toml has, which the CLI builds into the app
    /// and the release workflows stamp: not a number of its own.
    #[test]
    fn the_version_shown_is_the_one_built() {
        let manifest: toml::Table = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/ferrotwin.toml")).unwrap().parse().unwrap();
        let app = manifest["app"].as_table().unwrap();
        let built = format!("{} ({})", app["version"].as_str().unwrap(), app["build"].as_integer().unwrap());
        assert_eq!(version_label(env!("NIJII_APP_VERSION"), env!("NIJII_APP_BUILD")), built);
        assert_eq!(version_label("internal-42", "42"), "internal-42");
        assert_eq!(version_label("7", "7"), "7");
    }

    /// Once the runtime says what's installed, that's shown: the store build, whatever this
    /// library was compiled with.
    #[test]
    fn the_version_shown_is_the_installed_one() {
        ferrotwin::platform::platform_app("2.0.0".into(), "70".into());
        let shown = installed_version();
        ferrotwin::platform::platform_app(String::new(), String::new());
        assert_eq!(shown, "2.0.0 (70)");
    }
}
