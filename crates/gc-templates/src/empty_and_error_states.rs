//! Empty and error states: the full-region states an application shows in place of its content —
//! loading (nothing to show yet, with the spinner), empty (nothing created or picked yet, with
//! the one action that moves on), no results (a search or filter matched nothing, with Clear
//! filter) and error (what failed, the technical detail with a copy button, and Retry).
//!
//! One view, [`StateRegion`], draws whichever [`RegionState`] it holds with the Kit's `Empty`
//! parts, in one visual language for every state: an icon in the Kit's icon frame (the Kit's
//! spinner while loading; the danger colour only for an error), a one-line title, one sentence,
//! at most one action, and for an error the detail as the application reported it, in a framed
//! block with a copy button. It fills its parent and centres itself, so it replaces a list, a
//! table or a whole page body. Buttons only emit [`StateRegionEvent`]s; the application acts,
//! clears or retries and then renders its content again (or calls [`StateRegion::set_state`]).
//!
//! # Use
//!
//! ```ignore
//! let region = cx.new(|_| StateRegion::new(RegionState::Error {
//!     title: "Couldn't load projects".into(),
//!     message: "The server didn't answer. Check your connection and try again.".into(),
//!     detail: Some(error.to_string().into()),
//! }));
//! cx.subscribe(&region, |this, _, event: &StateRegionEvent, cx| match event {
//!     StateRegionEvent::ActionPressed => this.create_first_project(cx),
//!     StateRegionEvent::ClearFilter => this.clear_filter(cx),
//!     StateRegionEvent::Retry => this.reload(cx),
//! })
//! .detach();
//! // While the first page loads, and when it is in:
//! region.update(cx, |region, cx| region.set_state(RegionState::Loading {
//!     title: "Loading projects".into(),
//!     description: "Asking the server for your projects.".into(),
//! }, cx));
//! // In render, in place of the content, inside a parent with a definite size:
//! div().size_full().child(region.clone())
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up. Icons are `gpui_kit::assets::IconName`s; outside the Kit's default set they need
//! `gpui_kit::assets::AllAssets` or an `AssetSource` that adds them.
//!
//! # Adapt
//!
//! - [`RegionState`]: the words of each state come from the application, which knows the noun
//!   ("projects", "messages") and the facts (a server's name, where items come from). Keep the
//!   title to one line and the description to one sentence; the detail of an error is the
//!   technical cause and stays out of the sentence.
//! - [`no_results_description`] and `QUERY_MAX_CHARS`: how a query is quoted back.
//! - `NO_RESULTS_TITLE`, `CLEAR_FILTER`, `RETRY`, `DETAIL_HEADING`, `COPY_DETAIL`,
//!   `ERROR_ICON`, `NO_RESULTS_ICON`, `MEDIA_SIZE` (the icon frame), `MEDIA_ICON` and
//!   `DETAIL_WIDTH`.
//! - The empty state's action and Retry move forward and are primary buttons; Clear filter is
//!   an outline button.
//!
//! # Keys
//!
//! The actions are Kit buttons and the copy button a Kit clipboard button: Tab reaches them,
//! Enter or Space presses them.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::empty::{
    Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle,
};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Context, EventEmitter, FontWeight, Hsla, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Window, div, px,
};

const NO_RESULTS_TITLE: &str = "No results";
const CLEAR_FILTER: &str = "Clear filter";
const RETRY: &str = "Retry";
const DETAIL_HEADING: &str = "Details";
const COPY_DETAIL: &str = "Copy the details";
const NO_RESULTS_ICON: IconName = IconName::SearchX;
const ERROR_ICON: IconName = IconName::TriangleAlert;
/// The icon frame and the icon (or spinner) in it.
const MEDIA_SIZE: f32 = 40.;
const MEDIA_ICON: f32 = 20.;
/// The widest the framed detail of an error grows.
const DETAIL_WIDTH: f32 = 440.;
/// Longest query quoted back in full; a longer one is cut with an ellipsis.
const QUERY_MAX_CHARS: usize = 32;

/// What the region shows.
#[derive(Clone, Debug, PartialEq)]
pub enum RegionState {
    /// Work is under way and there is nothing earlier to show: the spinner, the title and the
    /// description, no action.
    Loading {
        title: SharedString,
        description: SharedString,
    },
    /// Nothing to show yet: nothing was created, or nothing is picked. `action` is the one
    /// button that moves on (creates the first item, connects); `None` when the person acts
    /// elsewhere, e.g. picks an item in a sidebar.
    Empty {
        icon: IconName,
        title: SharedString,
        description: SharedString,
        action: Option<RegionAction>,
    },
    /// The filter matched nothing; `query` is what was typed, empty when only other filters
    /// (a tag, a date range) are set.
    NoResults { query: SharedString },
    /// Loading failed. `message` says what happened in the person's words; `detail` is the
    /// technical cause, shown small in a framed block with a copy button.
    Error {
        title: SharedString,
        message: SharedString,
        detail: Option<SharedString>,
    },
}

/// The empty state's button: a short label and its icon.
#[derive(Clone, Debug, PartialEq)]
pub struct RegionAction {
    pub label: SharedString,
    pub icon: IconName,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateRegionEvent {
    /// The empty state's action.
    ActionPressed,
    ClearFilter,
    Retry,
}

pub struct StateRegion {
    state: RegionState,
}

impl EventEmitter<StateRegionEvent> for StateRegion {}

impl StateRegion {
    pub fn new(state: RegionState) -> Self {
        Self { state }
    }

    pub fn set_state(&mut self, state: RegionState, cx: &mut Context<Self>) {
        self.state = state;
        cx.notify();
    }
}

/// The no-results description: the query quoted back, cut to `QUERY_MAX_CHARS` characters, or
/// the filters in general when there is no query.
pub fn no_results_description(query: &str) -> SharedString {
    let query = query.trim();
    if query.is_empty() {
        return "Nothing matches the current filters. Clear them to see everything.".into();
    }
    let quoted = match query.char_indices().nth(QUERY_MAX_CHARS) {
        Some((cut, _)) => format!("{}…", query[..cut].trim_end()),
        None => query.to_owned(),
    };
    format!("Nothing matches “{quoted}”. Check the spelling or clear the filter.").into()
}

/// The icon frame with `media` (an icon or the spinner) in `color`, the title and the
/// description.
fn header(
    media: AnyElement,
    color: Hsla,
    title: SharedString,
    description: SharedString,
) -> EmptyHeader {
    EmptyHeader::new()
        .media(
            EmptyMedia::new()
                .with_variant(EmptyMediaVariant::Icon)
                .size(px(MEDIA_SIZE))
                .text_color(color)
                .child(media),
        )
        .title(
            EmptyTitle::new()
                .text_base()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .description(EmptyDescription::new().child(description))
}

fn icon(name: IconName) -> AnyElement {
    Icon::new(name).with_size(px(MEDIA_ICON)).into_any_element()
}

/// The detail of an error in a framed block: a heading with the copy button, then the text in
/// the theme's monospace font.
fn detail_box(detail: &SharedString, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    v_flex()
        .w_full()
        .max_w(px(DETAIL_WIDTH))
        .rounded(theme.radius)
        .border_1()
        .border_color(theme.border)
        .bg(theme.muted)
        .text_xs()
        .text_left()
        .overflow_hidden()
        .child(
            h_flex()
                .pl_3()
                .pr_1()
                .py_1()
                .border_b_1()
                .border_color(theme.border)
                .text_color(theme.muted_foreground)
                .font_weight(FontWeight::MEDIUM)
                .child(div().flex_1().child(DETAIL_HEADING))
                .child(
                    Clipboard::new("region-copy-detail")
                        .xsmall()
                        .tooltip(COPY_DETAIL)
                        .accessibility_label(COPY_DETAIL)
                        .value(detail.clone()),
                ),
        )
        .child(
            div()
                .px_3()
                .py_2()
                .text_color(theme.foreground)
                .font_family(theme.mono_font_family.clone())
                .child(detail.clone()),
        )
}

impl StateRegion {
    fn button(
        id: &'static str,
        label: SharedString,
        icon_name: IconName,
        event: StateRegionEvent,
        cx: &mut Context<Self>,
    ) -> Button {
        Button::new(id)
            .icon(Icon::new(icon_name).small())
            .label(label)
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(event)))
    }
}

impl Render for StateRegion {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (quiet, danger) = (theme.muted_foreground, theme.danger);
        let empty = match &self.state {
            RegionState::Loading { title, description } => Empty::new().header(header(
                Spinner::new().with_size(px(MEDIA_ICON)).into_any_element(),
                quiet,
                title.clone(),
                description.clone(),
            )),
            RegionState::Empty {
                icon: name,
                title,
                description,
                action,
            } => Empty::new()
                .header(header(
                    icon(*name),
                    quiet,
                    title.clone(),
                    description.clone(),
                ))
                .when_some(action.clone(), |empty, action| {
                    empty.content(
                        EmptyContent::new().child(
                            Self::button(
                                "region-action",
                                action.label,
                                action.icon,
                                StateRegionEvent::ActionPressed,
                                cx,
                            )
                            .primary(),
                        ),
                    )
                }),
            RegionState::NoResults { query } => Empty::new()
                .header(header(
                    icon(NO_RESULTS_ICON),
                    quiet,
                    NO_RESULTS_TITLE.into(),
                    no_results_description(query),
                ))
                .content(
                    EmptyContent::new().child(
                        Button::new("region-clear-filter")
                            .outline()
                            .label(CLEAR_FILTER)
                            .on_click(
                                cx.listener(|_, _, _, cx| cx.emit(StateRegionEvent::ClearFilter)),
                            ),
                    ),
                ),
            RegionState::Error {
                title,
                message,
                detail,
            } => Empty::new()
                .header(header(
                    icon(ERROR_ICON),
                    danger,
                    title.clone(),
                    message.clone(),
                ))
                .content(
                    EmptyContent::new()
                        .children(detail.as_ref().map(|detail| detail_box(detail, cx)))
                        .child(
                            Self::button(
                                "region-retry",
                                RETRY.into(),
                                IconName::RefreshCw,
                                StateRegionEvent::Retry,
                                cx,
                            )
                            .primary(),
                        ),
                ),
        };
        div().size_full().flex().child(empty)
    }
}

#[cfg(test)]
mod tests {
    use super::no_results_description;

    #[test]
    fn the_query_is_quoted_back_trimmed() {
        assert_eq!(
            no_results_description("  invoice  ").as_ref(),
            "Nothing matches “invoice”. Check the spelling or clear the filter."
        );
    }

    #[test]
    fn a_long_query_is_cut_on_a_character_boundary() {
        let query = "ünïcode ".repeat(10);
        let text = no_results_description(&query);
        assert!(text.contains("…”"), "{text}");
        let quoted = text.split('“').nth(1).unwrap().split('”').next().unwrap();
        assert!(
            quoted.chars().count() <= super::QUERY_MAX_CHARS + 1,
            "{quoted}"
        );
    }

    #[test]
    fn without_a_query_the_filters_are_named() {
        assert!(no_results_description("   ").starts_with("Nothing matches the current filters"));
    }
}
