//! Empty and error states: the three full-region states an application shows in place of its
//! content — empty (nothing created yet, with the action that creates the first item), no
//! results (a search or filter matched nothing, with Clear filter) and error (what failed, the
//! technical detail with a copy button, and Retry).
//!
//! One view, [`StateRegion`], draws whichever [`RegionState`] it holds with the Kit's `Empty`
//! parts: an icon in the Kit's icon frame, a title, a description and the actions. It fills its
//! parent and centres itself, so it replaces a list, a table or a whole page body. Buttons only
//! emit [`StateRegionEvent`]s; the application creates, clears or retries and then renders its
//! content again (or calls [`StateRegion::set_state`]).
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
//! - [`RegionState`]: the copy of each state comes from the application, which knows the noun
//!   ("projects", "messages").
//! - [`no_results_description`] and `QUERY_MAX_CHARS`: how a query is quoted back.
//! - `NO_RESULTS_TITLE`, `CLEAR_FILTER`, `RETRY`, `ERROR_ICON`, `NO_RESULTS_ICON`.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::empty::{
    Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle,
};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex};
use gpui_kit::{
    Context, EventEmitter, Hsla, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Window, div,
};

const NO_RESULTS_TITLE: &str = "No results";
const CLEAR_FILTER: &str = "Clear filter";
const RETRY: &str = "Retry";
const NO_RESULTS_ICON: IconName = IconName::SearchX;
const ERROR_ICON: IconName = IconName::TriangleAlert;
/// Longest query quoted back in full; a longer one is cut with an ellipsis.
const QUERY_MAX_CHARS: usize = 32;

/// What the region shows.
#[derive(Clone, Debug, PartialEq)]
pub enum RegionState {
    /// Nothing exists yet: `action` labels the primary button that creates the first item.
    Empty {
        icon: IconName,
        title: SharedString,
        description: SharedString,
        action: SharedString,
    },
    /// The filter matched nothing; `query` is what was typed, empty when only other filters
    /// (a tag, a date range) are set.
    NoResults { query: SharedString },
    /// Loading failed. `message` says what happened in the user's words; `detail` is the
    /// technical cause, shown small with a copy button.
    Error {
        title: SharedString,
        message: SharedString,
        detail: Option<SharedString>,
    },
}

pub enum StateRegionEvent {
    /// The empty state's primary action.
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

impl Render for StateRegion {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        // The icon in the Kit's icon frame, in `color`, above the title and the description.
        let header =
            |icon: IconName, color: Hsla, title: SharedString, description: SharedString| {
                EmptyHeader::new()
                    .media(
                        EmptyMedia::new()
                            .with_variant(EmptyMediaVariant::Icon)
                            .text_color(color)
                            .child(Icon::new(icon)),
                    )
                    .title(EmptyTitle::new().child(title))
                    .description(EmptyDescription::new().child(description))
            };
        let empty = match &self.state {
            RegionState::Empty {
                icon,
                title,
                description,
                action,
            } => Empty::new()
                .header(header(
                    *icon,
                    theme.foreground,
                    title.clone(),
                    description.clone(),
                ))
                .content(
                    EmptyContent::new().child(
                        Button::new("region-action")
                            .primary()
                            .icon(Icon::new(IconName::Plus).small())
                            .label(action.clone())
                            .on_click(
                                cx.listener(|_, _, _, cx| cx.emit(StateRegionEvent::ActionPressed)),
                            ),
                    ),
                ),
            RegionState::NoResults { query } => Empty::new()
                .header(header(
                    NO_RESULTS_ICON,
                    theme.foreground,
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
                    ERROR_ICON,
                    theme.danger,
                    title.clone(),
                    message.clone(),
                ))
                .content(
                    EmptyContent::new()
                        .children(detail.clone().map(|detail| {
                            h_flex()
                                .w_full()
                                .items_start()
                                .gap_2()
                                .p_2()
                                .rounded(theme.radius)
                                .bg(theme.muted)
                                .text_xs()
                                .text_left()
                                .text_color(theme.muted_foreground)
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .font_family(theme.mono_font_family.clone())
                                        .child(detail.clone()),
                                )
                                .child(
                                    Clipboard::new("region-copy-detail")
                                        .xsmall()
                                        .tooltip("Copy the details")
                                        .value(detail),
                                )
                        }))
                        .child(
                            Button::new("region-retry")
                                .outline()
                                .icon(Icon::new(IconName::RefreshCw).small())
                                .label(RETRY)
                                .on_click(
                                    cx.listener(|_, _, _, cx| cx.emit(StateRegionEvent::Retry)),
                                ),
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
