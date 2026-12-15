//! theme.toml held to spec/design-tokens.json, as the hand-written apps' generated DesignTokens
//! are: every role that stands for a design token has that token's value in light and dark mode,
//! and the type styles have the tokens' sizes. A contrast fix to the tokens then fails here until
//! theme.toml takes it (P-44: the ferrotwin app kept the pre-0a4e791 palette).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn nijii() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn theme() -> toml::Table {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("theme.toml")).unwrap();
    text.parse().expect("theme.toml parses")
}

fn tokens() -> serde_json::Value {
    let text = std::fs::read_to_string(nijii().join("spec/design-tokens.json")).unwrap();
    serde_json::from_str(&text).expect("design-tokens.json parses")
}

/// The palette as "name" / "family.shade" -> "#RRGGBB" (upper case).
fn palette(theme: &toml::Table) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (key, value) in theme["palette"].as_table().unwrap() {
        match value {
            toml::Value::Table(shades) => {
                for (shade, hex) in shades {
                    out.insert(format!("{key}.{shade}"), hex.as_str().unwrap().to_uppercase());
                }
            }
            hex => {
                out.insert(key.clone(), hex.as_str().unwrap().to_uppercase());
            }
        }
    }
    out
}

/// A role's color in one mode, as the spec writes it: "#rrggbb", or "rgba(r,g,b,a)" with an alpha.
fn resolve(palette: &BTreeMap<String, String>, written: &str) -> String {
    let (name, alpha) = written.split_once('@').map_or((written, None), |(n, a)| (n, Some(a)));
    let hex = if name.starts_with('#') { name.to_uppercase() } else { palette.get(name).unwrap_or_else(|| panic!("no palette color {name}")).clone() };
    match alpha {
        None => hex.to_lowercase(),
        Some(percent) => {
            let a: f64 = percent.trim_end_matches('%').parse::<f64>().unwrap() / 100.0;
            let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap();
            format!("rgba({},{},{},{a})", channel(1), channel(3), channel(5))
        }
    }
}

/// (light, dark) of a role.
fn role(theme: &toml::Table, palette: &BTreeMap<String, String>, name: &str) -> (String, String) {
    match &theme["colors"][name] {
        toml::Value::String(both) => (resolve(palette, both), resolve(palette, both)),
        toml::Value::Table(t) => {
            let light = resolve(palette, t["light"].as_str().unwrap());
            let dark = t.get("dark").map_or(light.clone(), |d| resolve(palette, d.as_str().unwrap()));
            (light, dark)
        }
        other => panic!("colors.{name} is {other}"),
    }
}

/// The roles that follow a token per mode: role -> the token's key in colors.light/dark.
const THEMED: &[(&str, &str)] = &[
    ("background", "background"),
    ("surface", "card"),
    ("surface_variant", "surface"),
    ("text", "text"),
    ("text_secondary", "textSecondary"),
    ("text_disabled", "textDisabled"),
    ("on_primary", "textOnPrimary"),
    ("border", "border"),
    ("divider", "divider"),
    ("border_focused", "borderFocused"),
    ("primary", "primary"),
    ("primary_light", "primaryLight"),
    ("primary_text", "primaryText"),
    ("icon_container", "iconContainer"),
    ("tint", "tint"),
    ("timer", "timer"),
    ("overlay", "overlay"),
    ("input_background", "inputBackground"),
    ("input_border", "inputBorder"),
    ("input_placeholder", "inputPlaceholder"),
    ("icon", "icon"),
    ("error", "error"),
    ("error_text", "errorText"),
    ("success_text", "success"),
    ("warning", "warning"),
    ("tertiary_container", "tertiaryContainer"),
    ("on_tertiary_container", "onTertiaryContainer"),
];

/// The fills that are the same in both modes (white on them): role -> its token.
const FIXED: &[(&str, &str)] = &[
    ("error_fill", "palette.semantic.error"),
    ("error_dark", "palette.semantic.errorDark"),
    ("emergency_idle", "palette.semantic.errorDark"),
    ("emergency_active", "palette.semantic.errorDark"),
    ("emergency_sweep", "palette.semantic.error"),
    ("success", "palette.semantic.success"),
    ("warning_fill", "colors.light.warning"),
    ("caution", "palette.semantic.warning"),
    ("on_status", "colors.light.textOnPrimary"),
];

fn token<'a>(tokens: &'a serde_json::Value, path: &str) -> &'a str {
    path.split('.').fold(tokens, |v, k| &v[k]).as_str().unwrap_or_else(|| panic!("no token {path}"))
}

/// "rgba(0,0,0,0.4)" and "#000000" compared without spaces, in lower case.
fn same(a: &str, b: &str) -> bool {
    let norm = |s: &str| s.replace(' ', "").to_lowercase();
    norm(a) == norm(b)
}

#[test]
fn the_color_roles_are_the_design_tokens() {
    let (theme, tokens) = (theme(), tokens());
    let palette = palette(&theme);
    let mut wrong = Vec::new();
    for (name, key) in THEMED {
        let (light, dark) = role(&theme, &palette, name);
        for (mode, got) in [("light", light), ("dark", dark)] {
            let want = token(&tokens, &format!("colors.{mode}.{key}"));
            if !same(&got, want) {
                wrong.push(format!("{name} ({mode}): {got}, the token {key} is {want}"));
            }
        }
    }
    for (name, path) in FIXED {
        let (light, dark) = role(&theme, &palette, name);
        let want = token(&tokens, path);
        if !same(&light, want) || !same(&dark, want) {
            wrong.push(format!("{name}: {light}/{dark}, {path} is {want}"));
        }
    }
    assert!(wrong.is_empty(), "theme.toml's roles differ from spec/design-tokens.json:\n{}", wrong.join("\n"));
}

#[test]
fn the_palette_scales_are_the_design_tokens() {
    let (theme, tokens) = (theme(), tokens());
    let palette = palette(&theme);
    for (family, scale) in [("purple", "primary"), ("gold", "secondary"), ("neutral", "neutral")] {
        for (shade, hex) in tokens["palette"][scale].as_object().unwrap() {
            let got = palette.get(&format!("{family}.{shade}")).unwrap_or_else(|| panic!("no {family}.{shade}"));
            assert!(same(got, hex.as_str().unwrap()), "{family}.{shade} is {got}, palette.{scale}.{shade} is {hex}");
        }
    }
}

#[test]
fn the_type_styles_are_the_design_tokens() {
    let (theme, tokens) = (theme(), tokens());
    let text = theme["text"].as_table().unwrap();
    for (style, key) in [("display", "display"), ("headline", "headline"), ("title", "title"), ("body_large", "bodyLarge"), ("body", "body"), ("body_bold", "bodyBold"), ("label", "label"), ("caption", "caption"), ("small", "small")] {
        let want = &tokens["typography"][key];
        let got = &text[style];
        let number = |v: Option<&toml::Value>| v.map_or(0.0, |v| v.as_float().or(v.as_integer().map(|i| i as f64)).unwrap());
        assert_eq!(number(got.get("size")), want["fontSize"].as_f64().unwrap(), "{style}'s size");
        assert_eq!(number(got.get("line")), want["lineHeight"].as_f64().unwrap(), "{style}'s line");
        assert_eq!(number(got.get("tracking")), want["letterSpacing"].as_f64().unwrap(), "{style}'s tracking");
        let weight = match got.get("weight").and_then(|w| w.as_str()) {
            None => "400",
            Some("medium") => "500",
            Some("semibold") => "600",
            Some("bold") => "700",
            Some(other) => panic!("{style}'s weight {other}"),
        };
        assert_eq!(weight, want["fontWeight"].as_str().unwrap(), "{style}'s weight");
    }
}

/// The countdowns don't grow with the user's text size (P-42), as the hand-written apps' don't:
/// at large text they pushed the checklist below the fold. ferrotwin's least cap is just over 1.
#[test]
fn the_countdowns_hardly_scale() {
    let theme = theme();
    for style in ["countdown", "countdown_small"] {
        let cap = theme["text"][style].get("max_scale").and_then(|m| m.as_float()).unwrap_or(f64::INFINITY);
        assert!(cap <= 1.01, "{style} grows to {cap} times the user's text size");
    }
    assert_eq!(theme["text"]["countdown"]["size"].as_integer(), Some(56), "the emergency's countdown is 56, as native");
}
