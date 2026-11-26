//! Find bar: a search input docked above a text the application shows, with a match counter,
//! previous / next buttons and a close button; matching is smart case (a query without capitals
//! ignores case).
//!
//! The bar owns the query and the current match. The application hands it the text to search
//! ([`FindBar::set_text`]) and draws the highlights itself from [`FindBar::matches`] and
//! [`FindBar::current_match`]: byte ranges into that text, non-overlapping and sorted. Matching
//! is the free function [`find_matches`], usable without the bar.
//!
//! # Use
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
//! The bar is open while the application renders it; it never hides itself. Kit components need
//! the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets that up.
//!
//! # Adapt
//!
//! - Call [`FindBar::set_text`] whenever the searched text changes; `cursor` decides which match
//!   becomes current when the query changes (the first one at or after it, wrapping).
//! - [`find_matches`]: replace to change the rule (whole words, regular expressions).
//! - `PLACEHOLDER` and the tooltips: the application's wording.
//!
//! # Keys
//!
//! Typing searches as you type. Enter goes to the next match, Shift+Enter to the previous one,
//! both wrapping. Escape closes. The previous / next buttons give the keyboard back to the input.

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
/// Room for the counter, so the buttons do not move as it changes.
const COUNTER_MIN_WIDTH: f32 = 72.;

pub enum FindBarEvent {
    /// The query was edited: every match, and the one that became current (the first at or after
    /// the cursor given to [`FindBar::set_text`]), if any.
    QueryChanged {
        matches: Vec<Range<usize>>,
        current: Option<Range<usize>>,
    },
    /// Enter, Shift+Enter or a button moved to this match.
    Stepped(Range<usize>),
    /// Escape or the close button: stop rendering the bar and refocus the text.
    Closed,
}

pub struct FindBar {
    input: Entity<InputState>,
    text: SharedString,
    /// Where the next query looks from: the owner's cursor, then the last match stepped to.
    cursor: usize,
    query: SharedString,
    matches: Vec<Range<usize>>,
    current: Option<usize>,
    _input_events: Subscription,
}

impl EventEmitter<FindBarEvent> for FindBar {}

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

    fn refresh(&mut self) {
        self.matches = find_matches(&self.text, &self.query);
        self.current = first_at_or_after(&self.matches, self.cursor);
    }

    fn search(&mut self, query: SharedString, cx: &mut Context<Self>) {
        self.query = query;
        self.refresh();
        cx.emit(FindBarEvent::QueryChanged {
            matches: self.matches.clone(),
            current: self.current_match(),
        });
        cx.notify();
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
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

    fn counter(&self) -> SharedString {
        match self.current {
            _ if self.query.is_empty() => SharedString::default(),
            None => "No results".into(),
            Some(ix) => format!("{}/{}", ix + 1, self.matches.len()).into(),
        }
    }
}

/// Every non-overlapping match of `query` in `text`, as byte ranges in order. Smart case: a query
/// without capitals matches ignoring case (`hello` finds `Hello`), one with a capital matches
/// exactly. An empty query matches nothing. A range always covers whole characters of `text`,
/// even where lowercasing changes a character's length.
pub fn find_matches(text: &str, query: &str) -> Vec<Range<usize>> {
    if query.is_empty() {
        return Vec::new();
    }
    if query.chars().any(char::is_uppercase) {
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
        let none_found = self.current.is_none() && !self.query.is_empty();
        let step = |id: &'static str, icon: IconName, tooltip: &'static str, forward: bool| {
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(icon)
                .tooltip(tooltip)
                .disabled(self.current.is_none())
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
                    .child(self.counter()),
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
    use super::{find_matches, first_at_or_after};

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
