//! The theme registry.
//!
//! A theme is one GPUI Kit theme file (`ThemeSet` JSON) that an application copies and then owns,
//! like a template. Every theme is one file of this crate, `themes/<id>.json`; the build script
//! registers whatever is in that directory, so adding a theme changes no other file. This crate
//! has no GPUI dependency: hosts apply a theme with `gc_showcase::apply_theme`.
//!
//! # Rules for a theme file
//!
//! 1. **A Kit theme file, nothing else.** It loads with the Kit's `ThemeRegistry` unchanged. The
//!    only addition is the top-level `description` (one sentence; the Kit ignores it).
//! 2. **One light and one dark variant**, named `<name> Light` and `<name> Dark`.
//! 3. **Complete.** Both variants set `font.family`, `font.size`, `mono_font.family`,
//!    `mono_font.size`, `radius`, `radius.lg` and `shadow`, so switching from any theme to any
//!    other leaves nothing of the previous one behind.
//! 4. **Bundled fonts only.** `font.family` and `mono_font.family` name a family of
//!    [`FONT_FAMILIES`]; hosts embed exactly those (`fonts/`), so a theme looks the same on every
//!    machine and in the browser.
//! 5. **Readable.** Text on its background meets WCAG AA (4.5:1) in both variants: `foreground`
//!    on `background`, each `*.foreground` on its own `*.background`, `muted.foreground` on
//!    `background`.
//! 6. **Colours are literal or Kit palette names** (`#rrggbb`, `neutral-200`), never a reference
//!    to another file.
//!
//! [`Theme::doc`] checks rules 1 to 4; rule 5 needs the Kit to resolve colours and is checked by
//! the off-screen renderer's tests.

use gc_contract::{ErrorCode, GpcError, ThemeDoc};
use serde_json::Value;

/// One registered theme.
pub struct Theme {
    /// Kebab-case, unique: the file stem, e.g. `neutral`.
    pub id: &'static str,
    /// The theme file, exactly as an application receives it.
    pub source: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/themes.rs"));

#[cfg(feature = "fonts")]
include!(concat!(env!("OUT_DIR"), "/fonts.rs"));

/// The font families a theme may name; `fonts/` holds their files (400 to 700 where the family
/// has them). `DejaVu Sans` is also GPUI's fallback for its system UI font, so hosts always load it.
pub const FONT_FAMILIES: &[&str] = &[
    "IBM Plex Sans",
    "IBM Plex Serif",
    "IBM Plex Mono",
    "Inter",
    "Geist",
    "DejaVu Sans",
    "DejaVu Sans Mono",
];

/// Every bundled font file, for `cx.text_system().add_fonts(..)`.
#[cfg(feature = "fonts")]
pub fn fonts() -> Vec<std::borrow::Cow<'static, [u8]>> {
    FONT_FILES.iter().map(|bytes| (*bytes).into()).collect()
}

/// The keys rule 3 requires of each variant.
const REQUIRED: [&str; 7] = [
    "font.family",
    "font.size",
    "mono_font.family",
    "mono_font.size",
    "radius",
    "radius.lg",
    "shadow",
];

impl Theme {
    /// The theme as commands and the viewer present it, or the rule it breaks.
    pub fn doc(&self) -> Result<ThemeDoc, GpcError> {
        let invalid = |message: String| {
            GpcError::new(
                ErrorCode::ThemeInvalid,
                format!("theme `{}`: {message}", self.id),
            )
        };
        let file: Value = serde_json::from_str(self.source)
            .map_err(|error| invalid(format!("not JSON: {error}")))?;
        let text = |value: &Value, key: &str| {
            value[key]
                .as_str()
                .filter(|text| !text.trim().is_empty())
                .map(str::to_owned)
                .ok_or_else(|| invalid(format!("`{key}` is missing or empty")))
        };
        let title = text(&file, "name")?;
        let summary = text(&file, "description")?;

        let variants = file["themes"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let variant = |mode: &str, label: &str| {
            let mut found = variants
                .iter()
                .filter(|variant| variant["mode"].as_str().unwrap_or("light") == mode);
            let (Some(variant), None) = (found.next(), found.next()) else {
                return Err(invalid(format!("needs exactly one {mode} variant")));
            };
            let expected = format!("{title} {label}");
            if variant["name"].as_str() != Some(&expected) {
                return Err(invalid(format!(
                    "the {mode} variant must be named `{expected}`"
                )));
            }
            for key in REQUIRED {
                if variant[key].is_null() {
                    return Err(invalid(format!("the {mode} variant does not set `{key}`")));
                }
            }
            for key in ["font.family", "mono_font.family"] {
                let family = text(variant, key)?;
                if !FONT_FAMILIES.contains(&family.as_str()) {
                    return Err(invalid(format!(
                        "the {mode} variant's `{key}` is `{family}`, which is not a bundled family"
                    )));
                }
            }
            Ok(variant)
        };
        let light = variant("light", "Light")?;
        let dark = variant("dark", "Dark")?;

        Ok(ThemeDoc {
            id: self.id.to_owned(),
            title,
            summary,
            author: file["author"].as_str().map(str::to_owned),
            default: [light, dark]
                .iter()
                .any(|variant| variant["is_default"].as_bool() == Some(true)),
            font_family: text(light, "font.family")?,
            mono_font_family: text(light, "mono_font.family")?,
            radius: light["radius"]
                .as_u64()
                .and_then(|radius| u32::try_from(radius).ok())
                .ok_or_else(|| invalid("`radius` must be a whole number of pixels".to_owned()))?,
            source: self.source.to_owned(),
        })
    }
}

/// Every valid theme in display order: the default first, then by title. A file that breaks a
/// rule is left out here and reported by [`Theme::doc`].
pub fn docs() -> Vec<ThemeDoc> {
    let mut docs: Vec<ThemeDoc> = THEMES.iter().filter_map(|theme| theme.doc().ok()).collect();
    docs.sort_by(|a, b| {
        b.default
            .cmp(&a.default)
            .then_with(|| a.title.cmp(&b.title))
    });
    docs
}

#[cfg(test)]
mod tests {
    use super::{THEMES, Theme};

    #[test]
    fn every_registered_theme_obeys_the_file_rules() {
        for theme in THEMES {
            if let Err(error) = theme.doc() {
                panic!("{error}");
            }
        }
    }

    #[test]
    fn exactly_one_theme_is_the_default() {
        let defaults: Vec<&str> = THEMES
            .iter()
            .filter(|theme| theme.doc().is_ok_and(|doc| doc.default))
            .map(|theme| theme.id)
            .collect();
        assert_eq!(defaults, ["neutral"]);
    }

    #[test]
    fn an_incomplete_variant_is_refused_with_the_missing_key() {
        let source = r#"{"name":"X","description":"d","themes":[
            {"name":"X Light","mode":"light","font.family":"Inter","font.size":16,
             "mono_font.family":"IBM Plex Mono","mono_font.size":13,"radius":6,"radius.lg":8,"shadow":true},
            {"name":"X Dark","mode":"dark","font.family":"Inter","font.size":16,
             "mono_font.family":"IBM Plex Mono","mono_font.size":13,"radius":6,"shadow":true}]}"#;
        let theme = Theme { id: "x", source };
        let error = theme.doc().unwrap_err();
        assert!(
            error.message.contains("dark") && error.message.contains("radius.lg"),
            "{error}"
        );
    }

    /// Quartz keeps the design system's palette (DESIGN_SYSTEM §2) and sets the same colour,
    /// editor/status and syntax keys in both variants, so neither falls back to a Kit default
    /// the other overrides.
    #[test]
    fn quartz_keeps_the_design_palette_in_both_variants() {
        use serde_json::Value;
        use std::collections::BTreeSet;

        let quartz = THEMES.iter().find(|theme| theme.id == "quartz").unwrap();
        let file: Value = serde_json::from_str(quartz.source).unwrap();
        let variant = |name: &str| {
            file["themes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|variant| variant["name"] == name)
                .unwrap_or_else(|| panic!("no variant `{name}`"))
                .clone()
        };
        let (light, dark) = (variant("Quartz Light"), variant("Quartz Dark"));
        let expected = [
            ("background", "#FFFFFF", "#1B1923"),
            ("foreground", "#1D1B26", "#F6F4FB"),
            ("sidebar.background", "#F6F5FA", "#15141D"),
            ("group_box.background", "#FBFAFE", "#201E29"),
            ("muted.foreground", "#68647B", "#B6B1C9"),
            ("link", "#4314DB", "#B59BFF"),
            ("ring", "#4314DB", "#B59BFF"),
            ("primary.background", "#4314DB", "#B59BFF"),
            ("primary.foreground", "#FFFFFF", "#1B102F"),
            ("sidebar.accent.background", "#E7E1FF", "#382E5A"),
            ("sidebar.accent.foreground", "#2D168F", "#EFEAFF"),
            ("border", "#24185414", "#E9E2FF24"),
        ];
        for (key, light_color, dark_color) in expected {
            assert_eq!(light["colors"][key], light_color, "Quartz Light `{key}`");
            assert_eq!(dark["colors"][key], dark_color, "Quartz Dark `{key}`");
        }
        for variant in [&light, &dark] {
            assert_eq!(variant["font.family"], "Inter");
            assert_eq!(variant["mono_font.family"], "IBM Plex Mono");
            assert_eq!(variant["radius"], 6);
            assert_eq!(variant["radius.lg"], 12);
        }

        let keys = |value: &Value| -> BTreeSet<String> {
            value.as_object().unwrap().keys().cloned().collect()
        };
        assert_eq!(keys(&light["colors"]), keys(&dark["colors"]));
        assert_eq!(keys(&light["highlight"]), keys(&dark["highlight"]));
        assert_eq!(
            keys(&light["highlight"]["syntax"]),
            keys(&dark["highlight"]["syntax"])
        );
    }
}
