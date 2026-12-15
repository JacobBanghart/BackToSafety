//! nijii's analytics (utils/analytics.ts, MainActivity.setUpAnalytics): nijii-core reports
//! events through its `Analytics`, and here they go to PostHog (ferrotwin-posthog) with the options
//! nijii's apps use. The key comes from POSTHOG_KEY when the library is built; without one
//! (dev and test builds) nothing is sent.

use nijii_core::alerts::{dial_failed_properties, save_failed_properties, DialTarget};
use nijii_core::analytics::{Analytics, AnalyticsEvent, SCREEN};
use nijii_core::store::StoreError;
use serde_json::{Map, Value};
use std::sync::{Arc, Mutex};
use ferrotwin::t;

pub(crate) use nijii_core::analytics::AnalyticsEvent as Event;

/// PostHog's options, as nijii's apps set them.
fn config() -> ferrotwin_posthog::Config {
    let host = option_env!("POSTHOG_HOST").filter(|h| !h.is_empty()).unwrap_or("https://us.i.posthog.com");
    ferrotwin_posthog::Config {
        key: option_env!("POSTHOG_KEY").unwrap_or("").into(),
        host: host.into(),
        // Off, as in both hand-written apps (a8d8404): the screens show medical details, the
        // safe word and phone numbers, which the privacy policy says never leave the phone.
        session_replay: false,
        error_tracking: true,
    }
}

/// At launch, before the store reports anything (data_migrated): PostHog, and nijii-core's sink.
pub(crate) fn start() {
    ferrotwin_posthog::setup(config());
    // A failed migration's report is sent at once, and Delete Account forgets the identity
    // (both apps' Analytics.flusher and .resetter).
    Analytics::set_flusher(ferrotwin_posthog::flush);
    Analytics::set_resetter(ferrotwin_posthog::reset);
    Analytics::set_sink(|name, properties| {
        // Debuggable builds write each event to logcat too, for checking without a PostHog project.
        if ferrotwin::platform::debuggable() {
            log::info!("analytics {name} {}", Value::Object(properties.clone()));
        }
        if name == SCREEN {
            let mut properties = properties.clone();
            let path = properties.remove("$screen_name").and_then(|p| p.as_str().map(str::to_owned)).unwrap_or_default();
            ferrotwin_posthog::screen(&path, &properties);
        } else {
            ferrotwin_posthog::capture(name, properties);
        }
    });
    // app/_layout.tsx reports each screen as its route path, on every navigation.
    let views = Arc::new(ScreenViews(Mutex::new(None)));
    ferrotwin::navigation::navigation_observe(views.clone());
    // The screen already showing, if the stack started first.
    ferrotwin::navigation::NavigationObserver::changed(&*views, ferrotwin::navigation::stack());
}

/// The device is the analytics identity (as on iOS).
pub(crate) fn identify(device_id: &str) {
    ferrotwin_posthog::identify(device_id);
}

/// An event with properties: `track(Event::ContactSaved, json!({ "is_edit": true }))`.
pub(crate) fn track(event: AnalyticsEvent, properties: Value) {
    Analytics::track(event, properties.as_object().cloned().unwrap_or_default());
}

pub(crate) fn event(event: AnalyticsEvent) {
    Analytics::track_bare(event);
}

/// screen_viewed, the explicit one some taps report (with where it came from).
pub(crate) fn screen_viewed(screen: &str, source: &str) {
    track(Event::ScreenViewed, serde_json::json!({ "screen": screen, "source": source }));
}

/// A named screen view some screens report themselves ("home", "settings").
pub(crate) fn screen(path: &str, properties: Value) {
    Analytics::screen(path, properties.as_object().cloned().unwrap_or_default());
}

/// onboarding_step_completed / _skipped.
pub(crate) fn step(completed: bool, step: &str) {
    let event = if completed { Event::OnboardingStepCompleted } else { Event::OnboardingStepSkipped };
    track(event, serde_json::json!({ "step": step }));
}

/// save_failed: the screen, what it was doing, and the error's type (never its message).
pub(crate) fn save_failed(screen: &str, action: &str, error: &StoreError) {
    Analytics::track(Event::SaveFailed, save_failed_properties(screen, action, Some(error.type_name())));
}

/// dial_failed, when nothing on the phone could dial.
pub(crate) fn dial_failed(target: DialTarget, screen: &str) {
    Analytics::track(Event::DialFailed, dial_failed_properties(target, screen));
}

/// Failures.kt dial: the dialer with `number`; when nothing on the phone dials, dial_failed and
/// an alert saying so.
pub(crate) fn dial(number: &str, target: DialTarget, screen: &'static str) {
    dial_then(number, target, screen, || ());
}

/// [`dial`], and `on_opened` once the dialer has opened, never otherwise: what's recorded as a
/// call made (911 called, its step, the incident's outcome) waits for it, as both hand-written
/// apps' `dial` (57e88e5). An iPad or a phone with no dialer records nothing as called.
pub(crate) fn dial_then(number: &str, target: DialTarget, screen: &'static str, on_opened: impl FnOnce() + Send + 'static) {
    let formatted = nijii_core::phone::format_phone_number(number);
    ferrotwin_links::open(&tel_uri(number), move |opened| {
        if opened {
            return on_opened();
        }
        dial_failed(target, screen);
        ferrotwin::dialog::alert(
            &t!("common:callUnavailable.title"),
            &t!("common:callUnavailable.message", number = formatted),
            &t!("common:ok"),
        );
    });
}

/// The tel: URI for a stored number: the core's `dial_string` (an extension becomes a pause and
/// its digits, as the hand-written apps dial since 9f83c87), with `#` escaped so it can't start
/// the URI's fragment. ferrotwin_links::dial would drop the pause (it keeps digits and `+*#`).
fn tel_uri(number: &str) -> String {
    format!("tel:{}", nijii_core::phone::dial_string(number).replace('#', "%23"))
}

/// The RN route path of each screen, as nijii reports screen views.
fn path(route: &str) -> Option<&'static str> {
    Some(match route {
        "Welcome" => "/onboarding",
        "Name" => "/onboarding/name",
        "Photo" => "/onboarding/photo",
        "Appearance" => "/onboarding/appearance",
        "Contact" => "/onboarding/contact",
        "Complete" => "/onboarding/complete",
        "Home" => "/",
        "Emergency" => "/emergency",
        "Readout" => "/readout",
        "Settings" => "/settings",
        "Contacts" => "/contacts",
        "Places" => "/destinations",
        "Profile" => "/profile",
        _ => return None,
    })
}

/// Reports the screen on top each time it changes.
struct ScreenViews(Mutex<Option<String>>);

impl ferrotwin::navigation::NavigationObserver for ScreenViews {
    fn changed(&self, stack: Vec<String>) {
        let top = stack.last().cloned();
        let mut last = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if *last == top {
            return;
        }
        last.clone_from(&top);
        drop(last);
        if let Some(path) = top.as_deref().and_then(path) {
            Analytics::screen(path, Map::new());
        }
        // What screens report as they open: Home's and Settings' named views
        // (HomeScreen.kt, SettingsScreen.kt), each onboarding step's view (TrackStepViewed).
        let step = match top.as_deref() {
            Some("Home") => return Analytics::screen("home", Map::new()),
            Some("Settings") => return Analytics::screen("settings", Map::new()),
            Some("Welcome") => "welcome",
            Some("Name") => "profile_name",
            Some("Photo") => "profile_photo",
            Some("Appearance") => "profile_appearance",
            Some("Contact") => "emergency_contact",
            Some("Complete") => "complete",
            _ => return,
        };
        track(Event::OnboardingStepViewed, serde_json::json!({ "step": step }));
    }
}

#[cfg(test)]
mod tests {
    /// The screens show medical details and the safe word: PostHog never records them.
    #[test]
    fn session_replay_is_off() {
        assert!(!super::config().session_replay);
    }

    /// An extension survives to the dialer as a pause, and a service code's `#` stays in the
    /// number rather than starting the URI's fragment.
    #[test]
    fn the_dialer_gets_the_extension() {
        assert_eq!(super::tel_uri("(555) 123-4567 ext. 12"), "tel:5551234567,12");
        assert_eq!(super::tel_uri("+1 555 0100"), "tel:+15550100");
        assert_eq!(super::tel_uri("*67#"), "tel:*67%23");
        assert_eq!(super::tel_uri("911"), "tel:911");
    }
}
