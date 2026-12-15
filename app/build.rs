//! The version and build the app shows in Settings, from ferrotwin.toml's [app]: the same values
//! the ferrotwin CLI writes into the APK (versionName, versionCode) and the iOS bundle, and the ones
//! the release workflows stamp there. Settings then can't show another number than what was
//! built (P-36; it showed a constant before). ferrotwin v0.3.0's runtime version may replace this.

fn main() {
    println!("cargo:rerun-if-changed=ferrotwin.toml");
    let text = std::fs::read_to_string("ferrotwin.toml").expect("ferrotwin.toml");
    let manifest: toml::Table = text.parse().expect("ferrotwin.toml parses");
    let app = manifest.get("app").and_then(|a| a.as_table()).expect("ferrotwin.toml has [app]");
    let version = app.get("version").and_then(|v| v.as_str()).expect("[app] version");
    let build = app.get("build").and_then(|b| b.as_integer()).expect("[app] build");
    println!("cargo:rustc-env=NIJII_APP_VERSION={version}");
    println!("cargo:rustc-env=NIJII_APP_BUILD={build}");
}
