//! Headless checks of the Kit's resolved themes, shared by authors and registry tests.

use std::sync::Arc;
use gc_contract::{ErrorCode, GpcError};
use gc_showcase::{apply_theme, gpui_kit as kit};
use kit::{HeadlessAppContext, Hsla, Rgba, component::{Theme, ThemeMode}};

const MODES: [ThemeMode; 2] = [ThemeMode::Light, ThemeMode::Dark];

fn invalid(message: impl Into<String>) -> GpcError {
    GpcError::new(ErrorCode::ThemeInvalid, message)
}

fn app() -> Result<HeadlessAppContext, GpcError> {
    let mut app = HeadlessAppContext::with_platform(
        crate::TEXT_SYSTEM.with(Arc::clone), Arc::new(kit::assets::AllAssets), || Ok(None),
    );
    app.update(|cx| {
        kit::init(cx);
        cx.text_system().add_fonts(gc_themes::fonts())
    }).map_err(|error| invalid(format!("Registering theme fonts: {error:#}")))?;
    Ok(app)
}

fn apply(source: &str, label: &str, mode: ThemeMode, cx: &mut kit::App) -> Result<(), GpcError> {
    apply_theme(source, mode, None, cx)
        .map_err(|error| invalid(format!("theme `{label}` {mode:?}: {error}")))
}

/// One WCAG AA failure, including the resolved (not JSON) colours.
#[derive(Debug)]
pub struct ContrastFailure {
    pub pair: &'static str,
    pub foreground: Hsla,
    pub background: Hsla,
    pub ratio: f64,
}

impl std::fmt::Display for ContrastFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let hex = |color: Hsla| {
            let rgb = color.to_rgb();
            let byte = |channel: f32| (channel.clamp(0., 1.) * 255.).round() as u8;
            format!("#{:02X}{:02X}{:02X}{:02X}", byte(rgb.r), byte(rgb.g), byte(rgb.b), byte(rgb.a))
        };
        write!(f, "{}: {} on {} = {:.3}:1 (requires 4.5:1)",
            self.pair, hex(self.foreground), hex(self.background), self.ratio)
    }
}

fn luminance(color: Rgba) -> f64 {
    let linear = |channel: f32| {
        let channel = f64::from(channel);
        if channel <= 0.04045 { channel / 12.92 } else { ((channel + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

/// WCAG contrast after compositing translucent surfaces over the app background and text
/// over its surface. An app background with alpha is composited onto the mode's canvas.
pub fn contrast_ratio(foreground: Hsla, background: Hsla, canvas: Hsla) -> f64 {
    let background = canvas.to_rgb().blend(background.to_rgb());
    let foreground = background.blend(foreground.to_rgb());
    let (a, b) = (luminance(foreground), luminance(background));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Exact pair inventory: foreground/background, muted_foreground/background, and
/// *_foreground/* for primary, secondary, accent, danger, success, warning, info,
/// popover, sidebar, sidebar_primary, sidebar_accent, group_box. Kit 0.8 exposes no
/// separate card colour pair; its card-like GroupBox uses group_box.
pub fn contrast_failures(theme: &Theme) -> Vec<ContrastFailure> {
    let pairs = [
        ("foreground/background", theme.foreground, theme.background),
        ("muted_foreground/background", theme.muted_foreground, theme.background),
        ("primary_foreground/primary", theme.primary_foreground, theme.primary),
        ("secondary_foreground/secondary", theme.secondary_foreground, theme.secondary),
        ("accent_foreground/accent", theme.accent_foreground, theme.accent),
        ("danger_foreground/danger", theme.danger_foreground, theme.danger),
        ("success_foreground/success", theme.success_foreground, theme.success),
        ("warning_foreground/warning", theme.warning_foreground, theme.warning),
        ("info_foreground/info", theme.info_foreground, theme.info),
        ("popover_foreground/popover", theme.popover_foreground, theme.popover),
        ("sidebar_foreground/sidebar", theme.sidebar_foreground, theme.sidebar),
        ("sidebar_primary_foreground/sidebar_primary", theme.sidebar_primary_foreground, theme.sidebar_primary),
        ("sidebar_accent_foreground/sidebar_accent", theme.sidebar_accent_foreground, theme.sidebar_accent),
        ("group_box_foreground/group_box", theme.group_box_foreground, theme.group_box),
    ];
    let canvas = if theme.mode.is_dark() { kit::black() } else { kit::white() };
    let canvas: Hsla = canvas.to_rgb().blend(theme.background.to_rgb()).into();
    pairs.into_iter().filter_map(|(pair, foreground, background)| {
        let ratio = contrast_ratio(foreground, background, canvas);
        (ratio < 4.5).then_some(ContrastFailure { pair, foreground, background, ratio })
    }).collect()
}

fn font_failure(family: &str, cx: &kit::App) -> Option<String> {
    if !gc_themes::FONT_FAMILIES.contains(&family) {
        return Some(format!("font family `{family}` is not a bundled family"));
    }
    let system = cx.text_system();
    let id = system.resolve_font(&kit::font(family.to_owned()));
    let resolved = system.get_font_for_id(id);
    if resolved.as_ref().is_some_and(|font| font.family.as_ref() == family) {
        None
    } else {
        Some(format!("font family `{family}` resolved to {:?}, not itself", resolved.map(|font| font.family)))
    }
}

/// Check an unregistered file in both modes. Reports every failing colour pair and font
/// together, rather than making an author fix one failure per invocation.
pub fn check_pack(source: &str, label: &str) -> Result<(), GpcError> {
    let mut app = app()?;
    let mut failures = Vec::new();
    for mode in MODES {
        app.update(|cx| -> Result<(), GpcError> {
            apply(source, label, mode, cx)?;
            let theme = Theme::global(cx);
            for failure in contrast_failures(theme) {
                failures.push(format!("theme `{label}` {mode:?}: {failure}"));
            }
            for family in [&theme.font_family, &theme.mono_font_family] {
                if let Some(failure) = font_failure(family, cx) {
                    failures.push(format!("theme `{label}` {mode:?}: {failure}"));
                }
            }
            Ok(())
        })?;
    }
    if failures.is_empty() { Ok(()) } else { Err(invalid(failures.join("\n"))) }
}

/// Verify every registered file loads through the same entry point as rendering.
pub fn check_theme_loads(themes: &[gc_themes::Theme]) -> Result<(), GpcError> {
    let mut app = app()?;
    for theme in themes {
        for mode in MODES {
            app.update(|cx| apply(theme.source, theme.id, mode, cx))?;
            eprintln!("PASS load {} {mode:?}", theme.id);
        }
    }
    Ok(())
}

/// Check every registered theme, retaining failures from all files.
pub fn check_theme_contrast(themes: &[gc_themes::Theme]) -> Result<(), GpcError> {
    let mut failures = Vec::new();
    for theme in themes {
        match check_pack(theme.source, theme.id) {
            Ok(()) => eprintln!("PASS contrast/fonts {} light dark", theme.id),
            Err(error) => failures.push(error.message),
        }
    }
    if failures.is_empty() { Ok(()) } else { Err(invalid(failures.join("\n"))) }
}

/// Verify the complete bundle, not only the families used by today's registry.
pub fn check_font_families() -> Result<(), GpcError> {
    app()?.update(|cx| {
        for family in gc_themes::FONT_FAMILIES {
            if let Some(failure) = font_failure(family, cx) { return Err(invalid(failure)); }
            eprintln!("PASS font {family} resolves to itself");
        }
        Ok(())
    })
}

fn resolved_differences(a: &Theme, b: &Theme) -> Vec<&'static str> {
    let mut fields = Vec::new();
    macro_rules! compare {
        ($($field:ident),+ $(,)?) => {
            $(if a.$field != b.$field { fields.push(stringify!($field)); })+
        };
    }
    compare!(colors, tokens, mode, font_family, font_size, mono_font_family,
        mono_font_size, radius, radius_lg, shadow);
    fields
}

/// Every ordered A→B pair must equal B in a fresh app. Compare all resolved colours and
/// tokens, both fonts/sizes, both radii, shadow and mode (not source-config identities).
pub fn check_theme_switching(themes: &[gc_themes::Theme]) -> Result<(), GpcError> {
    let mut switched = app()?;
    for b in themes {
        for mode in MODES {
            let expected = app()?.update(|cx| -> Result<Theme, GpcError> {
                apply(b.source, b.id, mode, cx)?;
                Ok(Theme::global(cx).clone())
            })?;
            for a in themes.iter().filter(|a| a.id != b.id) {
                switched.update(|cx| -> Result<(), GpcError> {
                    apply(a.source, a.id, mode, cx)?;
                    apply(b.source, b.id, mode, cx)?;
                    let fields = resolved_differences(Theme::global(cx), &expected);
                    if !fields.is_empty() {
                        return Err(invalid(format!("switch {} -> {} {mode:?} differs from a fresh app: {}", a.id, b.id, fields.join(", "))));
                    }
                    Ok(())
                })?;
            }
            eprintln!("PASS switching all predecessors -> {} {mode:?}", b.id);
        }
    }
    Ok(())
}

/// Report upstream baseline defects without silently lowering the AA threshold.
pub fn builtin_contrast_failures() -> Result<Vec<String>, GpcError> {
    let mut app = app()?;
    let mut failures = Vec::new();
    for mode in MODES {
        app.update(|cx| {
            Theme::change(mode, None, cx);
            for failure in contrast_failures(Theme::global(cx)) {
                failures.push(format!("Kit built-in {mode:?}: {failure}"));
            }
        });
    }
    Ok(failures)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wcag_known_ratios_and_alpha() {
        assert!((contrast_ratio(kit::black(), kit::white(), kit::white()) - 21.).abs() < 0.001);
        assert_eq!(contrast_ratio(kit::white(), kit::white(), kit::white()), 1.);
        let invisible = Hsla { a: 0., ..kit::black() };
        assert_eq!(contrast_ratio(invisible, kit::white(), kit::white()), 1.);
    }

    #[test]
    fn loading_rejects_a_missing_variant() {
        let error = check_pack(r#"{"name":"Broken","themes":[{"mode":"light"}]}"#, "broken").unwrap_err();
        assert_eq!(error.code, ErrorCode::ThemeInvalid);
        assert!(error.message.contains("broken") && error.message.contains("dark"));
    }

    #[test]
    fn contrast_rejects_low_contrast_with_complete_diagnostics() {
        app().unwrap().update(|cx| {
            let theme = Theme::global_mut(cx);
            theme.foreground = kit::white();
            theme.background = kit::white();
            let failures = contrast_failures(theme);
            let failure = failures.iter().find(|failure| failure.pair == "foreground/background").unwrap();
            assert_eq!(failure.ratio, 1.);
            assert!(failure.to_string().contains("#FFFFFFFF on #FFFFFFFF = 1.000:1"));
        });
    }

    #[test]
    fn font_check_rejects_an_unknown_family() {
        app().unwrap().update(|cx| {
            let failure = font_failure("Not A Bundled Font", cx).unwrap();
            assert!(failure.contains("Not A Bundled Font") && failure.contains("not a bundled family"));
        });
    }

    #[test]
    fn switching_rejects_an_incomplete_theme() {
        let themes = [
            gc_themes::Theme { id: "wide", source: r#"{"themes":[
                {"mode":"light","font.family":"IBM Plex Sans","font.size":16,"mono_font.family":"IBM Plex Mono","mono_font.size":13,"radius":99,"radius.lg":8,"shadow":true},
                {"mode":"dark","font.family":"IBM Plex Sans","font.size":16,"mono_font.family":"IBM Plex Mono","mono_font.size":13,"radius":99,"radius.lg":8,"shadow":true}]}"# },
            gc_themes::Theme { id: "incomplete", source: r#"{"themes":[
                {"mode":"light","font.family":"IBM Plex Sans","font.size":16,"mono_font.family":"IBM Plex Mono","mono_font.size":13,"radius.lg":8,"shadow":true},
                {"mode":"dark","font.family":"IBM Plex Sans","font.size":16,"mono_font.family":"IBM Plex Mono","mono_font.size":13,"radius.lg":8,"shadow":true}]}"# },
        ];
        let error = check_theme_switching(&themes).unwrap_err();
        assert!(error.message.contains("wide -> incomplete"), "{error}");
    }
}
