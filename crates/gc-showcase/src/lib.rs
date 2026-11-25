//! The showcase contract.
//!
//! A [`Showcase`] is one example of GPUI Kit components that a host can mount in a window: the
//! windowed gallery shows it to a person, the headless renderer draws it into a PNG for an agent,
//! and its `source` is what both copy from. Authors write showcases; hosts never know which ones
//! exist — they receive a [`Registry`].
//!
//! Host duties, in order, before calling [`Showcase::build`]:
//! 1. `gpui_kit::init(cx)` once per app, and register the fonts themes may name
//!    (`cx.text_system().add_fonts(gc_themes::fonts())`);
//! 2. select the theme: [`apply_theme`] for a theme file, or `gpui_kit::component::Theme::change`
//!    for the Kit's built-in one;
//! 3. open a window of [`Showcase::size`] logical pixels;
//! 4. wrap the built view in `gpui_kit::base::Root::new(view, window, cx)`.
//!
//! `build` therefore runs before the window has its `Root`. A showcase that shows an overlay
//! (`window.open_dialog`, a popup) opens it from a deferred callback (`window.defer`), never from
//! `build` itself; hosts draw frames until the showcase settles.
//!
//! Author duties: the view's root element is [`stage`], every colour comes from `cx.theme()`, and
//! the showcase reads no file, network, clock or random source, so two renders are identical.

use std::rc::Rc;

use gc_contract::{ErrorCode, GpcError, ShowcaseMeta};
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode, ThemeSet};
use gpui_kit::{AnyView, App, Div, Styled as _, Window, div};

/// The dependency every showcase and host builds against, re-exported so they name one crate.
pub use gpui_kit;

/// What a showcase demonstrates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    /// Variants and states of one component, by its catalog name (`gc_contract::ComponentDoc::name`).
    Component(&'static str),
    /// One template mounted with fixture data, by its id (`gc_templates::Template::id`): the
    /// template's usage example.
    Template(&'static str),
}

/// One mountable example.
pub struct Showcase {
    /// Kebab-case, unique in a registry, e.g. `button-variants`.
    pub id: &'static str,
    pub title: &'static str,
    pub subject: Subject,
    /// Logical `(width, height)` of the window the showcase is designed for.
    pub size: (u32, u32),
    /// The showcase module's source: `include_str!` of its own file.
    pub source: &'static str,
    /// Builds the showcase's root view in the host's window.
    pub build: fn(&mut Window, &mut App) -> AnyView,
}

impl Showcase {
    /// The serializable part, as commands emit it.
    pub fn meta(&self) -> ShowcaseMeta {
        ShowcaseMeta {
            id: self.id.to_owned(),
            title: self.title.to_owned(),
            subject: match self.subject {
                Subject::Component(name) => gc_contract::Subject::Component(name.to_owned()),
                Subject::Template(id) => gc_contract::Subject::Template(id.to_owned()),
            },
            width: self.size.0,
            height: self.size.1,
            source: self.source.to_owned(),
        }
    }
}

/// Where a host gets its showcases from. Ids are unique; order is the display order.
pub type Registry = fn() -> Vec<Showcase>;

/// The root element of every showcase: fills the window, paints the theme's background and
/// foreground, and keeps the content off the window edge.
pub fn stage(cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .size_full()
        .p_6()
        .bg(theme.background)
        .text_color(theme.foreground)
}

/// Makes a theme file the app's theme and shows its `mode` variant.
///
/// `source` is a GPUI Kit theme file (`ThemeSet` JSON) with one light and one dark variant, such
/// as `gc_themes::Theme::source`. Both variants are installed, so a later
/// `Theme::change(mode, ..)` switches within the same theme. Theme files are complete (see
/// `gc-themes`), so nothing of the previously applied theme remains.
pub fn apply_theme(
    source: &str,
    mode: ThemeMode,
    window: Option<&mut Window>,
    cx: &mut App,
) -> Result<(), GpcError> {
    let invalid = |message: String| GpcError::new(ErrorCode::ThemeInvalid, message);
    let set: ThemeSet = serde_json::from_str(source)
        .map_err(|error| invalid(format!("the theme file is not a GPUI Kit theme: {error}")))?;
    let variant = |dark: bool| {
        set.themes
            .iter()
            .find(|config| config.mode.is_dark() == dark)
            .cloned()
            .map(Rc::new)
            .ok_or_else(|| {
                let mode = if dark { "dark" } else { "light" };
                invalid(format!("theme `{}` has no {mode} variant", set.name))
            })
    };
    let (light, dark) = (variant(false)?, variant(true)?);
    let theme = Theme::global_mut(cx);
    theme.light_theme = light;
    theme.dark_theme = dark;
    Theme::change(mode, window, cx);
    Ok(())
}
