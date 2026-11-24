//! The showcase contract.
//!
//! A [`Showcase`] is one example of GPUI Kit components that a host can mount in a window: the
//! windowed gallery shows it to a person, the headless renderer draws it into a PNG for an agent,
//! and its `source` is what both copy from. Authors write showcases; hosts never know which ones
//! exist — they receive a [`Registry`].
//!
//! Host duties, in order, before calling [`Showcase::build`]:
//! 1. `gpui_kit::init(cx)` once per app;
//! 2. select the theme mode (`gpui_kit::component::Theme::change`);
//! 3. open a window of [`Showcase::size`] logical pixels;
//! 4. wrap the built view in `gpui_kit::base::Root::new(view, window, cx)`.
//!
//! Author duties: the view's root element is [`stage`], every colour comes from `cx.theme()`, and
//! the showcase reads no file, network, clock or random source, so two renders are identical.

use gc_contract::{ShowcaseKind, ShowcaseMeta};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{AnyView, App, Div, Styled as _, Window, div};

/// The dependency every showcase and host builds against, re-exported so they name one crate.
pub use gpui_kit;

/// One mountable example.
pub struct Showcase {
    /// Kebab-case, unique in a registry, e.g. `button-variants`.
    pub id: &'static str,
    pub title: &'static str,
    pub kind: ShowcaseKind,
    /// `gc_contract::ComponentDoc::name` this showcase demonstrates; `None` for a template.
    pub component: Option<&'static str>,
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
            kind: self.kind,
            component: self.component.map(str::to_owned),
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
