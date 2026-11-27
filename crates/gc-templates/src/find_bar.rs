//! Find bar: a search input docked above a text the application shows, with a match counter,
//! previous / next buttons and a close button; matching is smart case (a query without capitals
//! ignores case, [`ignores_case`]).
//!
//! The bar owns the query. It is used one of two ways:
//!
//! - **The bar searches** a text it is given. The application hands it the text
//!   ([`FindBar::set_text`]) and draws the highlights itself from [`FindBar::matches`] and
//!   [`FindBar::current_match`]: byte ranges into that text, non-overlapping and sorted. The bar
//!   counts and steps through its own matches. Matching is the free function [`find_matches`],
//!   usable without the bar.
//! - **The application searches** what it holds (a log of fifty thousand lines, off the UI
//!   thread). It reads the query from [`FindBarEvent::QueryChanged`] or [`FindBar::query`],
//!   reports what it found with [`FindBar::set_found`], and hears [`FindStep`] when the person
//!   asks for the next or previous match: it moves its current match itself and reports again.
//!   The first call of [`FindBar::set_found`] chooses this way, for the life of the bar; make it
//!   (with `None`) when the bar is created, before the person types.
//!
//! # Use
//!
//! The bar searches:
//!
//! ```ignore
//! let bar = cx.new(|cx| FindBar::new(window, cx));
//! bar.update(cx, |bar, cx| bar.set_text(document_text, cursor_offset, cx));
//! cx.subscribe(&bar, |this, _, event: &FindBarEvent, cx| match event {
//!     FindBarEvent::QueryChanged { current, .. } => this.select(current.clone(), cx),
//!     FindBarEvent::Stepped(range) => this.select(Some(range.clone()), cx),
//!     FindBarEvent::Closed => this.close_find(cx), // stop rendering the bar, refocus the text
//! })
//! .detach();
//! // Ctrl+F: seed with the selection (optional), then focus.
//! bar.update(cx, |bar, cx| {
//!     bar.set_query(selection, window, cx);
//!     bar.focus(window, cx);
//! });
//! // In render, while the bar is open, above the text:
//! v_flex().size_full().child(bar.clone()).child(text_view)
//! // Highlight every range of `bar.read(cx).matches()`, the current one more strongly.
//! ```
//!
//! The application searches:
//!
//! ```ignore
//! let bar = cx.new(|cx| {
//!     let mut bar = FindBar::new(window, cx);
//!     bar.set_found(None, cx); // this way, from the start
//!     bar
//! });
//! cx.subscribe(&bar, |this, _, event: &FindBarEvent, cx| match event {
//!     // Start matching `query` in the background (an empty query matches nothing); until it
//!     // reports, the bar says it is searching.
//!     FindBarEvent::QueryChanged { query, .. } => this.start_search(query.clone(), cx),
//!     FindBarEvent::Closed => this.close_find(cx),
//!     FindBarEvent::Stepped(_) => {}
//! })
//! .detach();
//! cx.subscribe(&bar, |this, _, step: &FindStep, cx| this.move_current(*step, cx)).detach();
//! // Whenever the matching (or the current match) changes:
//! bar.update(cx, |bar, cx| bar.set_found(Some(Found { current: Some(4), total: 17 }), cx));
//! ```
//!
//! The bar is open while the application renders it; it never hides itself. Kit components need
//! the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets that up.
//!
//! # Adapt
//!
//! - The bar searches: call [`FindBar::set_text`] whenever the searched text changes; `cursor`
//!   decides which match becomes current when the query changes (the first one at or after it,
//!   wrapping).
//! - The application searches: match with the same rule as the bar ([`find_matches`] on each
//!   line, or [`ignores_case`] for a matcher of its own); report `None` while a search runs and
//!   [`Found`] when it is done, and again after each step.
//! - [`find_matches`] and [`ignores_case`]: replace to change the rule (whole words, regular
//!   expressions).
//! - `PLACEHOLDER`, `SEARCHING`, `NO_RESULTS` and the tooltips: the application's wording.
//!
//! # Keys
//!
//! Typing searches as you type. Enter goes to the next match, Shift+Enter to the previous one
//! (the bar searches: both wrapping; the application searches: [`FindStep`], and the application
//! decides). Escape closes. The previous / next buttons give the keyboard back to the input.

use std::ops::Range;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, h_flex,
};
use gpui_kit::{
    AppContext as _, ClickEvent, Context, Entity, EventEmitter, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div,
    px,
};

const PLACEHOLDER: &str = "Find";
/// The counter while the application's search runs.
const SEARCHING: &str = "Searching…";
const NO_RESULTS: &str = "No results";
/// Room for the counter, so the buttons do not move as it changes.
const COUNTER_MIN_WIDTH: f32 = 72.;

pub enum FindBarEvent {
    /// The query was edited (typing, [`FindBar::set_query`]): the query, and, when the bar
    /// searches, every match and the one that became current (the first at or after the cursor
    /// given to [`FindBar::set_text`]), if any. When the application searches, `matches` is
    /// empty and `current` is `None`.
    QueryChanged {
        matches: Vec<Range<usize>>,
        current: Option<Range<usize>>,
        query: SharedString,
    },
    /// The bar searches: Enter, Shift+Enter or a button moved to this match.
    Stepped(Range<usize>),
    /// Escape or the close button: stop rendering the bar and refocus the text.
    Closed,
}

/// The application searches: Enter, Shift+Enter or a button asked for the next or previous
/// match. The application moves its current match and reports it with [`FindBar::set_found`].
/// Emitted only once there is a match to step to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FindStep {
    Next,
    Previous,
}

/// What the application's search found: `total` matches, and the position of the current one
/// among them (zero based), if one is current.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub current: Option<usize>,
    pub total: usize,
}

/// Who counts the matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Counting {
    /// The bar, over the text it was given.
    Own,
    /// The application; `None` while its search runs.
    Reported(Option<Found>),
}

pub struct FindBar {
    input: Entity<InputState>,
    text: SharedString,
    /// Where the next query looks from: the owner's cursor, then the last match stepped to.
    cursor: usize,
    query: SharedString,
    matches: Vec<Range<usize>>,
    current: Option<usize>,
    counting: Counting,
    _input_events: Subscription,
}

impl EventEmitter<FindBarEvent> for FindBar {}
impl EventEmitter<FindStep> for FindBar {}

impl FindBar {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(PLACEHOLDER));
        let _input_events = cx.subscribe_in(&input, window, Self::on_input_event);
        Self {
            input,
            text: SharedString::default(),
            cursor: 0,
            query: SharedString::default(),
            matches: Vec::new(),
            current: None,
            counting: Counting::Own,
            _input_events,
        }
    }

    /// The text to search and the owner's cursor in it (a byte offset). Recomputes the matches
    /// without emitting: the owner changed the text and reads [`Self::matches`] when it renders.
    pub fn set_text(&mut self, text: SharedString, cursor: usize, cx: &mut Context<Self>) {
        self.text = text;
        self.cursor = cursor;
        self.refresh();
        cx.notify();
    }

    /// Put `query` in the input (a selection to search for) and search for it.
    pub fn set_query(
        &mut self,
        query: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let query = query.into();
        self.input
            .update(cx, |input, cx| input.set_value(query.clone(), window, cx));
        self.search(query, cx);
    }

    /// Focus the input with its text selected, so typing replaces the query.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
    }

    /// Every match of the query in the text: sorted, non-overlapping byte ranges.
    pub fn matches(&self) -> &[Range<usize>] {
        &self.matches
    }

    pub fn current_match(&self) -> Option<Range<usize>> {
        self.current.map(|ix| self.matches[ix].clone())
    }

    /// The query in the input.
    pub fn query(&self) -> &SharedString {
        &self.query
    }

    /// What the application's search found, or `None` while it runs. The first call makes the
    /// application the one that searches, for the life of the bar: from then on the counter
    /// shows what was reported and stepping emits [`FindStep`]. A changed query reads as
    /// searching until the next report.
    pub fn set_found(&mut self, found: Option<Found>, cx: &mut Context<Self>) {
        self.counting = Counting::Reported(found);
        cx.notify();
    }

    fn refresh(&mut self) {
        self.matches = find_matches(&self.text, &self.query);
        self.current = first_at_or_after(&self.matches, self.cursor);
    }

    fn search(&mut self, query: SharedString, cx: &mut Context<Self>) {
        self.query = query.clone();
        self.refresh();
        if let Counting::Reported(found) = &mut self.counting {
            *found = None;
        }
        cx.emit(FindBarEvent::QueryChanged {
            matches: self.matches.clone(),
            current: self.current_match(),
            query,
        });
        cx.notify();
    }

    /// What the counter counts: the bar's own matches, or the application's report.
    fn found(&self) -> Option<Found> {
        match self.counting {
            Counting::Own => Some(Found {
                current: self.current,
                total: self.matches.len(),
            }),
            Counting::Reported(found) => found,
        }
    }

    fn can_step(&self) -> bool {
        self.found().is_some_and(|found| found.total > 0)
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        if !self.can_step() {
            return;
        }
        if let Counting::Reported(_) = self.counting {
            cx.emit(if forward {
                FindStep::Next
            } else {
                FindStep::Previous
            });
            return;
        }
        let Some(current) = self.current else {
            return;
        };
        let count = self.matches.len();
        let next = if forward {
            (current + 1) % count
        } else {
            (current + count - 1) % count
        };
        self.current = Some(next);
        self.cursor = self.matches[next].start;
        cx.emit(FindBarEvent::Stepped(self.matches[next].clone()));
        cx.notify();
    }

    fn on_input_event(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                let query = input.read(cx).value();
                self.search(query, cx);
            }
            InputEvent::PressEnter { shift, .. } => self.step(!shift, cx),
            InputEvent::Focus | InputEvent::Blur => {}
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        cx.emit(FindBarEvent::Closed);
    }
}

/// What the counter says of `found` for `query`: nothing for an empty query, that the search
/// runs (`None`), that nothing was found, or the current match's place among them (`4/17`, or
/// `–/17` with none current).
fn counter_text(query: &str, found: Option<Found>) -> SharedString {
    match found {
        _ if query.is_empty() => SharedString::default(),
        None => SEARCHING.into(),
        Some(Found { total: 0, .. }) => NO_RESULTS.into(),
        Some(Found {
            current: Some(ix),
            total,
        }) => format!("{}/{total}", ix + 1).into(),
        Some(Found {
            current: None,
            total,
        }) => format!("–/{total}").into(),
    }
}

/// Whether matching `query` ignores case: smart case, it does unless the query has a capital.
/// [`find_matches`] follows it; an application that matches itself applies it too.
pub fn ignores_case(query: &str) -> bool {
    !query.chars().any(char::is_uppercase)
}

/// Every non-overlapping match of `query` in `text`, as byte ranges in order. Smart case: a query
/// without capitals matches ignoring case (`hello` finds `Hello`), one with a capital matches
/// exactly ([`ignores_case`]). An empty query matches nothing. A range always covers whole
/// characters of `text`, even where lowercasing changes a character's length.
pub fn find_matches(text: &str, query: &str) -> Vec<Range<usize>> {
    if query.is_empty() {
        return Vec::new();
    }
    if !ignores_case(query) {
        return text
            .match_indices(query)
            .map(|(at, found)| at..at + found.len())
            .collect();
    }
    // `text` lowercased, with the source offset of the character each folded byte comes from.
    let mut folded = String::with_capacity(text.len());
    let mut origin = Vec::with_capacity(text.len() + 1);
    for (at, c) in text.char_indices() {
        let before = folded.len();
        // `İ` lowercases to `i` plus a combining dot, which a typed `i` would never match.
        if c == 'İ' {
            folded.push('i');
        } else {
            folded.extend(c.to_lowercase());
        }
        origin.extend(std::iter::repeat_n(at, folded.len() - before));
    }
    origin.push(text.len());
    folded
        .match_indices(&query.to_lowercase())
        .map(|(at, found)| {
            let start = origin[at];
            let last = origin[at + found.len() - 1];
            start..last + text[last..].chars().next().map_or(0, char::len_utf8)
        })
        .collect()
}

/// Index of the first match starting at or after `offset`, wrapping to the first match.
fn first_at_or_after(matches: &[Range<usize>], offset: usize) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    Some(matches.iter().position(|m| m.start >= offset).unwrap_or(0))
}

impl Render for FindBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let found = self.found();
        let none_found = !self.query.is_empty() && found.is_some_and(|found| found.total == 0);
        let can_step = self.can_step();
        let step = |id: &'static str, icon: IconName, tooltip: &'static str, forward: bool| {
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(icon)
                .tooltip(tooltip)
                .disabled(!can_step)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.step(forward, cx);
                    this.input.update(cx, |input, cx| input.focus(window, cx));
                }))
        };

        h_flex()
            .id("find-bar")
            .flex_shrink_0()
            .gap_1()
            .px_2()
            .py_1()
            .bg(theme.tab_bar)
            .border_b_1()
            .border_color(theme.border)
            // The input lets an Escape it does not use bubble up to here.
            .on_action(cx.listener(|this, _: &Escape, _, cx| this.close(cx)))
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&self.input)
                        .small()
                        .prefix(Icon::new(IconName::Search).small().text_color(muted)),
                ),
            )
            .child(
                div()
                    .min_w(px(COUNTER_MIN_WIDTH))
                    .text_xs()
                    .text_color(if none_found { theme.danger } else { muted })
                    .child(counter_text(&self.query, found)),
            )
            .child(step(
                "find-previous",
                IconName::ChevronUp,
                "Previous match (Shift+Enter)",
                false,
            ))
            .child(step(
                "find-next",
                IconName::ChevronDown,
                "Next match (Enter)",
                true,
            ))
            .child(
                Button::new("find-close")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Close)
                    .tooltip("Close (Escape)")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close(cx))),
            )
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the glob would bring in GPUI's `test` attribute in place of the built-in one.
    use super::{
        Found, NO_RESULTS, SEARCHING, counter_text, find_matches, first_at_or_after, ignores_case,
    };

    #[test]
    fn case_is_ignored_unless_the_query_has_a_capital() {
        assert!(ignores_case("timeout"));
        assert!(ignores_case("5000ms"));
        assert!(ignores_case(""));
        assert!(!ignores_case("Timeout"));
        assert!(!ignores_case("ÜNÏ"));
    }

    #[test]
    fn the_counter_says_searching_until_a_report_then_the_place_among_the_total() {
        assert!(counter_text("", None).is_empty());
        assert!(counter_text("", Some(Found::default())).is_empty());
        assert_eq!(counter_text("x", None).as_ref(), SEARCHING);
        assert_eq!(
            counter_text("x", Some(Found::default())).as_ref(),
            NO_RESULTS
        );
        let fourth = Found {
            current: Some(3),
            total: 17,
        };
        assert_eq!(counter_text("x", Some(fourth)).as_ref(), "4/17");
        let none_current = Found {
            current: None,
            total: 17,
        };
        assert_eq!(counter_text("x", Some(none_current)).as_ref(), "–/17");
    }

    #[test]
    fn a_lowercase_query_ignores_case() {
        assert_eq!(
            find_matches("Hello hello HELLO", "hello"),
            [0..5, 6..11, 12..17]
        );
    }

    #[test]
    fn a_query_with_a_capital_matches_exactly() {
        let matches = find_matches("Hello hello HELLO", "Hello");
        assert_eq!(matches.first(), Some(&(0..5)));
        assert_eq!(matches.len(), 1);
        assert!(find_matches("hello", "Hello").is_empty());
    }

    #[test]
    fn matches_do_not_overlap() {
        assert_eq!(find_matches("aaaaa", "aa"), [0..2, 2..4]);
    }

    #[test]
    fn an_empty_query_matches_nothing() {
        assert!(find_matches("anything", "").is_empty());
        assert!(find_matches("", "a").is_empty());
    }

    #[test]
    fn multi_byte_text_keeps_ranges_on_character_boundaries() {
        let text = "Ünïcode ÜNÏCODE — naïve İstanbul";
        let found = find_matches(text, "ünïcode");
        assert_eq!(found.len(), 2);
        for range in &found {
            assert!(text.is_char_boundary(range.start) && text.is_char_boundary(range.end));
        }
        assert_eq!(&text[found[1].clone()], "ÜNÏCODE");
        // `İ` folds to a single `i`, and the range still covers the whole `İ`.
        let found = find_matches(text, "istanbul");
        assert_eq!(found.len(), 1);
        assert_eq!(&text[found[0].clone()], "İstanbul");
    }

    #[test]
    fn the_current_match_is_the_first_at_or_after_the_cursor_wrapping() {
        let matches = [2..4, 10..12, 20..22];
        assert_eq!(first_at_or_after(&matches, 0), Some(0));
        assert_eq!(first_at_or_after(&matches, 10), Some(1));
        assert_eq!(first_at_or_after(&matches, 21), Some(0));
        assert_eq!(first_at_or_after(&[], 0), None);
    }
}
