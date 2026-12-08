//! nijii (Back to Safety) in twinui: nijii's own Rust core (the store, rules, translations and
//! emergency logic its hand-written Android and iOS apps use) under screens written as
//! `screen!`s. The app crate holds no Kotlin or Swift; what's left to port is marked "gap:".

use std::sync::{Arc, OnceLock};

use nijii_core::alerts::ScheduledAlert;
use nijii_core::emergency_away::AlertScheduler;
use nijii_core::emergency_away::EmergencyAway;
use nijii_core::{Store, Translations, Translator};
use twinui::t;

uniffi::setup_scaffolding!();

mod analytics;
// The components every screen uses (`twinui::components!`): a module, so the editor sees them.
mod components;
mod contacts;
mod destinations;
pub(crate) mod emergency;
pub(crate) mod home;
mod onboarding;
mod profile;
mod readout;
pub(crate) mod settings;

struct Nijii {
    /// The store locks its own connection; screens and EmergencyAway share it.
    store: Arc<Store>,
    away: Arc<EmergencyAway>,
}

/// nijii's catalog (../i18n/locales; twinui.toml [i18n]), compiled in once.
static CATALOG: &twinui::i18n::Catalog = twinui::catalog!();

static NIJII: OnceLock<Nijii> = OnceLock::new();

/// At launch (twinui.toml `start`): nijii's catalog (../i18n/locales, twinui.toml
/// [i18n]), and the database where the RN, KMP and rust-port apps keep it (so an update keeps the
/// data, and ui-diff-seed's rows show).
#[uniffi::export]
pub fn start() {
    twinui::i18n::install(CATALOG);
    // 11 messages say {{emergencyNumber}}; nijii's catalog has the number itself.
    twinui::i18n::default_arg("emergencyNumber", || t!("common:emergencyNumber"));
    static ANALYTICS: std::sync::Once = std::sync::Once::new();
    ANALYTICS.call_once(analytics::start);
    NIJII.get_or_init(|| {
        let path = twinui::platform::data_dir().join("SQLite/nijii.db");
        let store = open_store(&path);
        // The photos a save or Delete Account leaves behind: the person's face is in each.
        store.set_photo_cleaner(Some(Box::new(|keeping| clean_photos(&twinui::platform::data_dir(), keeping))));
        // Seeds, and reports data_migrated if opening migrated a database the RN app left.
        let _ = nijii_core::startup::seed_and_report_migration(&store);
        if let Ok(id) = store.device_id() {
            analytics::identify(&id);
        }
        let store = Arc::new(store);
        let away = Arc::new(EmergencyAway::new(store.clone(), Arc::new(Notifier)));
        Nijii { store, away }
    });
    // nijii's clock test seam, in debuggable builds (as nijii's -PtestSeams builds): its
    // emergency flows freeze and advance time with backtosafety://debug/clock links.
    if twinui::platform::debuggable() {
        nijii_core::clock::AppClock::set_test_seams(true);
        twinui::platform::on_link(|url| {
            nijii_core::clock::AppClock::handle_link(url);
        });
    }
    apply_theme(&store().setting(Store::THEME_PREFERENCE).ok().flatten().unwrap_or_default());
    // app_ready: the cold start's length, then how ready the app is for an emergency.
    twinui::platform::on_first_frame(|startup_ms| {
        let mut properties = store().readiness_properties().unwrap_or_default();
        properties.insert("startup_ms".into(), startup_ms.into());
        properties.insert("notifications_enabled".into(), twinui_notifications::enabled().into());
        if let Some(exact) = twinui_notifications::exact_alarms() {
            properties.insert("exact_alarms".into(), exact.into());
        }
        nijii_core::analytics::Analytics::track(analytics::Event::AppReady, properties);
    });
    // A first launch (or one before onboarding finished) starts at Welcome, not Home. One the
    // OS ended mid-onboarding starts at Welcome too: twinui restores the navigation after this,
    // and only onto an empty stack (a twinui follow-up); the steps keep what was typed (#[saved]).
    if !store().is_onboarded().unwrap_or(false) {
        twinui::navigation::reset(onboarding::Welcome::ROUTE);
    }
    // The channels' names in Settings, in the language of the moment.
    twinui::i18n::on_change(|| {
        use twinui_notifications::{Channel, Importance};
        // From Android 8 the channel says how it vibrates, so each alert has its own (nijii's
        // CountdownNotifications, the same ids): a short double tap for the warning, long pulses
        // once time is up.
        twinui_notifications::channel(Channel { vibration_ms: vec![0, 30, 80, 30], ..Channel::new(WARNING_CHANNEL, &t!("emergency:alerts.warning.channel"), Importance::High) });
        twinui_notifications::channel(Channel { vibration_ms: vec![0, 500, 200, 500], ..Channel::new(EXPIRED_CHANNEL, &t!("emergency:alerts.expired.channel"), Importance::High) });
        // The running search's, named as the hand-written app names it (a phone updated from
        // it shows the same channel in Settings).
        twinui_notifications::channel(Channel::new(emergency::ONGOING_CHANNEL, &t!("emergency:ongoing.channel"), Importance::Low));
    });
    twinui_notifications::on_opened(|_| open_emergency());
    // A photo pick whose answer comes to a new process (Android ended the app while the picker
    // was up), as the native PhotoPicker's saved camera target: kept for the screen that asked.
    twinui_photos::on_pick_after_restart(profile::picked_after_restart);
    // What the hand-written app posted itself survives the update to this one: its countdown
    // alerts (iOS requests still pending, and the ones in the shade) and, on Android, its
    // ongoing countdown. Left there, its "Time to call 911" could go off after this app was told
    // the person was found. Each launch takes them down (cheap, and nothing posts them any more);
    // this app's alerts have their own ids. A tap on one already in the shade opens the
    // emergency, as it did there (its intent's `open_emergency`).
    twinui_notifications::cancel_legacy(legacy_notifications());
    twinui_notifications::on_legacy_opened(&[LEGACY_OPEN_EMERGENCY], |_| open_emergency());
    // A search the last process left running (a crash, a restart, an update): only leaving its
    // screen arms the alerts, and that never came.
    if let Ok(Some(active)) = store().active_emergency() {
        emergency::resume(&active);
    }
}

/// The hand-written app's notifications (android/…/CountdownService.kt NOTIFICATION_ID, and
/// CountdownNotifications.kt NOTIFICATION_ID_BASE + each alert; ios/…/CountdownNotifications.swift
/// `countdown-<key>`).
fn legacy_notifications() -> twinui_notifications::LegacyIds {
    twinui_notifications::LegacyIds { android: vec![99, 100, 101], ios: vec!["countdown-warning".into(), "countdown-expired".into()] }
}
/// The extra its notifications' taps carried (CountdownNotifications.EXTRA_OPEN_EMERGENCY).
const LEGACY_OPEN_EMERGENCY: &str = "open_emergency";

/// A tapped countdown alert (or the ongoing countdown) opens the emergency, if it's still running
/// (nijii's App.kt): the screen already on the stack (under the readout, say), never a second
/// one, which would start a new emergency when revealed after this one ends. A failed read
/// still opens it: the screen says so, with Retry, which is better than a tap that does nothing.
/// Not over onboarding, which has no emergency to show.
fn open_emergency() {
    let store = store();
    if store.active_emergency().is_ok_and(|e| e.is_none()) || store.is_onboarded().is_ok_and(|o| !o) {
        return;
    }
    let route = emergency::Emergency::ROUTE;
    if twinui::navigation::stack().iter().any(|r| r == route) {
        while twinui::navigation::current().as_deref() != Some(route) && twinui::navigation::back() {}
    } else {
        twinui::navigation::push(route);
    }
}

/// The files the photo flow writes, where the person's face is in each: the saved profile photos
/// (`profile_photo_*` in the files directory, spec/storage.md) except the one at `keeping` (a
/// file:// URI, none if None), and the picker's, camera's and cropper's temporary files beside it
/// (Android's cache directory, iOS's tmp). The hand-written apps' PhotoFiles.clean / cleanPhotos.
/// Best effort: a file that won't go is left for the next call.
fn clean_photos(data_dir: &std::path::Path, keeping: Option<&str>) {
    let keep = keeping.and_then(nijii_core::photo::photo_file_name);
    let remove = |dir: &std::path::Path, doomed: &dyn Fn(&str) -> bool| {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if doomed(name) && entry.file_type().is_ok_and(|t| t.is_file()) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    };
    remove(data_dir, &|name| name.starts_with("profile_photo_") && Some(name) != keep.as_deref());
    // twinui-photos' copy (twinui_photo_), the cropper's output (cropped) and its camera shot
    // (tmp_image_file).
    let temporary = |name: &str| ["twinui_photo_", "cropped", "tmp_image_file"].iter().any(|p| name.starts_with(p));
    if let Some(container) = data_dir.parent() {
        for dir in ["cache", "tmp"] {
            remove(&container.join(dir), &temporary);
        }
    }
}

/// The database at `path`. One that can't open (a full disk, no permission) still starts the
/// app, on a store whose every call fails with that error, so each screen shows its own load or
/// save error, as the iOS app does (c5c2e96). Never a crash at launch.
fn open_store(path: &std::path::Path) -> Store {
    Store::open(path).unwrap_or_else(|e| {
        log::error!("nijii.db didn't open: {e}");
        Store::failed(e)
    })
}

/// The catalog as nijii-core's Translations (each locale's `ns:a.b` entries nested again), for
/// its functions that take one.
fn core_translations() -> Translations {
    use serde_json::{Map, Value};
    let catalog = CATALOG;
    let mut locales = std::collections::HashMap::new();
    for locale in catalog.locales() {
        let mut namespaces: std::collections::HashMap<String, Map<String, Value>> = std::collections::HashMap::new();
        for (key, text) in catalog.entries(locale) {
            let Some((ns, path)) = key.split_once(':') else { continue };
            let mut node = namespaces.entry(ns.to_owned()).or_default();
            let mut parts = path.split('.').peekable();
            while let Some(part) = parts.next() {
                if parts.peek().is_none() {
                    node.insert(part.to_owned(), Value::String(text.to_owned()));
                } else {
                    let next = node.entry(part.to_owned()).or_insert_with(|| Value::Object(Map::new()));
                    let Value::Object(next) = next else { break };
                    node = next;
                }
            }
        }
        locales.insert(locale.to_owned(), namespaces);
    }
    Translations::new(locales)
}

/// The app light, dark, or following the system, as nijii's theme setting says ("light",
/// "dark", "system").
pub(crate) fn apply_theme(theme: &str) {
    twinui::appearance::set(match theme {
        "light" => twinui::appearance::Appearance::Light,
        "dark" => twinui::appearance::Appearance::Dark,
        _ => twinui::appearance::Appearance::System,
    });
}

/// A picked photo, moved where nijii keeps them (the files directory, as
/// profile_photo_<epochMs>.jpg; spec/storage.md): its file:// URI, as nijii stores it.
pub(crate) fn keep_photo(photo: twinui_photos::Photo) -> Option<String> {
    let twinui_photos::Photo::Picked { path } = photo else { return None };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let dest = twinui::platform::data_dir().join(format!("profile_photo_{now}.jpg"));
    // A rename fails across file systems; then copy.
    if std::fs::rename(&path, &dest).is_err() {
        std::fs::copy(&path, &dest).ok()?;
        let _ = std::fs::remove_file(&path);
    }
    Some(format!("file://{}", dest.display()))
}

/// The store (opened by [`start`]).
pub(crate) fn store() -> Arc<Store> {
    NIJII.get().expect("start() ran").store.clone()
}

/// The emergency countdown's alerts while its screen isn't showing (nijii-core's EmergencyAway).
pub(crate) fn away() -> Arc<EmergencyAway> {
    NIJII.get().expect("start() ran").away.clone()
}

/// A namespace's translator in the app's language, for nijii-core's functions that take one.
pub(crate) fn translator(ns: &str) -> Translator {
    static CORE: OnceLock<Arc<Translations>> = OnceLock::new();
    CORE.get_or_init(|| Arc::new(core_translations())).translator(&twinui::i18n::language(), ns)
}

/// A time as the phone shows it, in its locale and time zone: "9:05:07 AM", "09:05:07" (JS's
/// toLocaleTimeString, as nijii's).
pub(crate) fn local_time(epoch_ms: i64) -> String {
    twinui::platform::format_date(epoch_ms, "jms")
}

/// A date and time as the phone shows them, in its locale and time zone: "10/6/2026, 9:00:00 AM"
/// (JS's toLocaleString, as nijii's).
pub(crate) fn local_date_time(epoch_ms: i64) -> String {
    twinui::platform::format_date(epoch_ms, "yMdjms")
}

/// A clock time as the phone says it, in its locale and time zone: "9:05 AM", "09:05" (nijii's
/// localeClock, for the spoken script).
pub(crate) fn local_clock(epoch_ms: i64) -> String {
    twinui::platform::format_date(epoch_ms, "jm")
}

/// The day of a time, in the phone's time zone (nijii's AppClock.dateOf).
pub(crate) fn local_date(epoch_ms: i64) -> chrono::NaiveDate {
    nijii_core::clock::AppClock::date_of(epoch_ms, twinui::platform::utc_offset_minutes() * 60)
}

/// Today in the phone's time zone, on nijii's clock.
pub(crate) fn today() -> chrono::NaiveDate {
    let local = AppClockNow::now() + i64::from(twinui::platform::utc_offset_minutes()) * 60_000;
    chrono::DateTime::from_timestamp_millis(local).map(|d| d.date_naive()).unwrap_or_default()
}

struct AppClockNow;
impl AppClockNow {
    fn now() -> i64 {
        nijii_core::clock::AppClock::now_ms()
    }
}

/// EmergencyAway's notifications, through twinui-notifications (nijii's CountdownNotifications).
pub(crate) struct Notifier;

const WARNING_CHANNEL: &str = "emergency_countdown_warning";
const EXPIRED_CHANNEL: &str = "emergency_countdown_expired";

impl AlertScheduler for Notifier {
    fn schedule(&self, alerts: Vec<ScheduledAlert>) {
        // The core's times are on its clock (frozen and moved by the test seam); the phone's are
        // real. Each alert keeps its distance from now, as nijii's own scheduler does.
        let clock_now = nijii_core::clock::AppClock::now_ms();
        let real_now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
        // One id per alert, so a new time replaces the old one. Nothing is cancelled first: this
        // runs at each launch of a running search, where what went off stays in the shade, and
        // what's left out has gone off. (iOS's cancel_all finishes later, and would take these.)
        for scheduled in alerts {
            let (id, channel, title, body) = match scheduled.alert {
                nijii_core::emergency::CountdownAlert::Warning => (1, WARNING_CHANNEL, t!("emergency:alerts.warning.title"), t!("emergency:alerts.warning.body")),
                nijii_core::emergency::CountdownAlert::Expired => (2, EXPIRED_CHANNEL, t!("emergency:alerts.expired.title"), t!("emergency:alerts.expired.body")),
            };
            twinui_notifications::schedule(twinui_notifications::Alert {
                id,
                channel: channel.into(),
                title,
                body,
                at_ms: real_now + (scheduled.fire_at_ms - clock_now),
                time_sensitive: true,
            });
        }
    }

    fn cancel_all(&self) {
        twinui_notifications::cancel_all();
    }
}

/// The language is the process's, and tests run in parallel: a test that reads English words
/// holds this for reading, and one that switches the language holds it for writing.
#[cfg(test)]
pub(crate) static TEST_LANGUAGE: std::sync::RwLock<()> = std::sync::RwLock::new(());

#[cfg(test)]
pub(crate) fn english_for_this_test() -> std::sync::RwLockReadGuard<'static, ()> {
    TEST_LANGUAGE.read().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::CATALOG;

    /// A store update from the hand-written app keeps a notification channel, and what the user
    /// set on it, only under the same id: another id is a second channel in Settings beside the
    /// old one, orphaned. These are the ids it creates (CountdownNotifications.channelId,
    /// CountdownService.CHANNEL_ID), checked against its Kotlin while that's in the repository.
    #[test]
    fn channels_keep_the_hand_written_apps_ids() {
        let ids = [crate::WARNING_CHANNEL, crate::EXPIRED_CHANNEL, crate::emergency::ONGOING_CHANNEL];
        assert_eq!(ids, ["emergency_countdown_warning", "emergency_countdown_expired", "emergency_ongoing"]);
        let kotlin = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../android/app/src/main/kotlin/com/backtosafety/app/emergency");
        if let (Ok(service), Ok(alerts)) = (
            std::fs::read_to_string(kotlin.join("CountdownService.kt")),
            std::fs::read_to_string(kotlin.join("CountdownNotifications.kt")),
        ) {
            assert!(service.contains(&format!("CHANNEL_ID = \"{}\"", crate::emergency::ONGOING_CHANNEL)), "CountdownService.CHANNEL_ID changed");
            assert!(alerts.contains("fun channelId(alert: CountdownAlert) = \"emergency_countdown_${alert.key}\""), "CountdownNotifications.channelId changed");
        }
    }

    /// nijii's words for a table's rows are keys made at run time (`i18n::format(&format!(…))`),
    /// which nothing checks when the crate compiles, so here: the tables are closed, the catalog
    /// isn't theirs.
    #[test]
    fn keys_made_from_tables_are_in_the_catalog() {
        let english: Vec<&str> = CATALOG.entries("en").map(|(key, _)| key).collect();
        let keys = crate::destinations::CATEGORIES.iter().map(|(key, _)| format!("destinations:categories.{key}"))
            .chain(crate::destinations::RISKS.iter().map(|risk| format!("destinations:riskLevels.{risk}")))
            .chain(crate::contacts::ROLES.iter().map(|role| format!("contacts:roles.{role}")))
            .chain(nijii_core::mobility::MOBILITY_OPTION_KEYS.iter().map(|(_, key)| format!("profile:{key}")));
        for key in keys {
            assert!(english.contains(&key.as_str()), "no `{key}` in the catalog");
        }
    }
}
