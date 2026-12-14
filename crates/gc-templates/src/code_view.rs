//! Code view: read-only text on the Kit's code editor — highlighted as the language the
//! application names, line numbers in the gutter, no wrapping — under a slim bar with the number
//! of lines and a Copy button. The text can be searched with the editor's own search, selected
//! and copied in part, or copied whole with the button. Before the first text, or for an empty
//! one, the bar says nothing and offers no Copy: there is nothing to count or copy.
//!
//! [`CodeView`] is plain data in, events out: the application hands it the finished text with
//! [`CodeView::set_text`] whenever the text changes, and hears [`CodeViewEvent::Copied`] after
//! Copy put the whole text on the clipboard. A text equal to the one shown is ignored, so the
//! application may hand it over on every refresh; a new text keeps the scroll position.
//!
//! Setting a text is the expensive call: the Kit's `set_value` is proportional to the text and
//! highlights it again, so it happens once per changed text, never per frame (the line count is
//! taken then too). A frame draws the visible lines only. Copy copies the text on the person's
//! click.
//!
//! # Use
//!
//! ```ignore
//! let code = cx.new(|cx| CodeView::new("json".into(), window, cx));
//! cx.subscribe(&code, |this, _, event: &CodeViewEvent, cx| match event {
//!     CodeViewEvent::Copied => this.say("Copied the text", cx),
//! })
//! .detach();
//! // When a text is ready (rendered off the UI thread):
//! code.update(cx, |code, cx| code.set_text(text, window, cx));
//! // In render, inside a parent with a definite size:
//! div().size_full().child(code.clone())
//! ```
//!
//! The editor needs the window's root to be the Kit's `Root`. Highlighting needs the Kit's
//! grammar for the language, which the application enables as a `gpui-kit` feature:
//! `tree-sitter` brings JSON, `tree-sitter-yaml` YAML, `tree-sitter-rust` Rust, and so on. A
//! language the build has no grammar for, or that the Kit does not know, shows plain text.
//!
//! # Adapt
//!
//! - The language: a name the Kit's highlighter knows (`json`, `yaml`, `rust`, …), given to
//!   [`CodeView::new`].
//! - With `find-bar`: to search with that template instead of the editor's own search, add
//!   `.searchable(false)` to the editor in [`CodeView::new`] (Ctrl-F or Cmd-F then reaches the
//!   application), give the bar the same text, and show its current match with
//!   [`CodeView::select`].
//! - `BAR_HEIGHT`, `COPY_ALL`, `TEXT_LABEL`, and [`lines_caption`] for the count: geometry and
//!   wording. The count is secondary text in tabular figures, so a refreshed text that changes it
//!   does not make the bar's text jitter.
//!
//! # Keys
//!
//! A click or Tab puts the keyboard in the text: the arrows and Page Up / Page Down move, Shift
//! extends the selection, Ctrl-C or Cmd-C copies it, Ctrl-F or Cmd-F opens the editor's search.
//! Copy is a Kit button: Tab reaches it, Enter or Space presses it.

use std::ops::Range;
use std::sync::Arc;

use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::input::{Editor, EditorState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, FontFeatures,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, rems,
};

/// Height of the bar above the text, in rems.
const BAR_HEIGHT: f32 = 2.25;
const COPY_ALL: &str = "Copy all";
/// The text's accessible name.
const TEXT_LABEL: &str = "Text";
/// The noun of [`lines_caption`], for one line and for any other number.
const LINE: &str = "line";
const LINES: &str = "lines";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CodeViewEvent {
    /// Copy put the whole text on the clipboard.
    Copied,
}

/// The number of lines of `text`: a last line without a line break counts, an empty text has
/// none.
pub fn line_count(text: &str) -> usize {
    let breaks = text.bytes().filter(|byte| *byte == b'\n').count();
    breaks + usize::from(!text.is_empty() && !text.ends_with('\n'))
}

/// What the bar says of `lines`: `1 line`, `10,000 lines`.
pub fn lines_caption(lines: usize) -> SharedString {
    let digits = lines.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let noun = if lines == 1 { LINE } else { LINES };
    format!("{grouped} {noun}").into()
}

/// Digits of one width (OpenType `tnum`), so counts line up and do not jitter as they change.
fn tabular_figures() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// The view: the bar and the read-only editor. See the module documentation.
pub struct CodeView {
    editor: Entity<EditorState>,
    /// The text shown; also what Copy copies.
    text: SharedString,
    /// What the bar says, worked out when the text is set.
    caption: SharedString,
}

impl EventEmitter<CodeViewEvent> for CodeView {}

impl CodeView {
    /// An empty view that highlights its text as `language`.
    pub fn new(language: SharedString, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let editor = cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .language(language)
                .replaceable(false);
            state.set_soft_wrap(false, window, cx);
            state.set_readonly(true, cx);
            state
        });
        Self {
            editor,
            text: SharedString::default(),
            caption: lines_caption(0),
        }
    }

    /// Shows `text`, unless it equals the text shown. The scroll position stays (clamped to the
    /// new text by the editor); the selection and an open search's position start over. To show
    /// another document from its start, follow with `select(0..0, cx)`.
    pub fn set_text(&mut self, text: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if self.text == text {
            return;
        }
        self.caption = lines_caption(line_count(&text));
        let value = text.clone();
        self.editor.update(cx, |editor, cx| {
            let offset = editor.scroll_offset();
            editor.set_value(value, window, cx);
            editor.set_scroll_offset(offset, cx);
        });
        self.text = text;
        cx.notify();
    }

    /// Selects `range`, byte offsets into the text, and scrolls it into view: e.g. the current
    /// match of a `find-bar`.
    pub fn select(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.editor
            .update(cx, |editor, cx| editor.set_selected_range(range, cx));
    }

    /// Keeps the selection drawn while `focus` has the keyboard or contains what has it, e.g.
    /// the region around a `find-bar`, so its current match shows while the person types.
    pub fn set_selection_focus(&mut self, focus: Option<FocusHandle>, cx: &mut Context<Self>) {
        self.editor
            .update(cx, |editor, cx| editor.set_selection_focus(focus, cx));
    }

    /// Puts the keyboard in the text, e.g. when a `find-bar` closes.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor
            .update(cx, |editor, cx| editor.focus(window, cx));
    }
}

impl Render for CodeView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let theme = cx.theme();
        let shown = !self.text.is_empty();
        let copy = shown.then(|| {
            Clipboard::new("code-view-copy")
                .xsmall()
                .tooltip(COPY_ALL)
                .accessibility_label(COPY_ALL)
                .value(self.text.clone())
                .on_copied(move |_, _, cx| {
                    // Fails only once the view is gone, when nobody is left to tell.
                    view.update(cx, |_, cx| cx.emit(CodeViewEvent::Copied)).ok();
                })
        });
        // Nothing to count takes no room: the bar keeps its height, so the text does not move
        // when the first text arrives.
        let caption = shown.then(|| {
            div()
                .min_w_0()
                .truncate()
                .text_xs()
                .font_features(tabular_figures())
                .text_color(theme.muted_foreground)
                .child(self.caption.clone())
        });
        let bar = h_flex()
            .id("code-view-bar")
            .role(Role::Toolbar)
            .aria_label(TEXT_LABEL)
            .h(rems(BAR_HEIGHT))
            .flex_shrink_0()
            .gap_1()
            .pl_3()
            .pr_2()
            .border_b_1()
            .border_color(theme.border)
            .children(caption)
            .child(div().flex_1())
            .children(copy);
        v_flex()
            .id("code-view")
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(bar)
            .child(
                div().flex_1().min_h_0().child(
                    Editor::new(&self.editor)
                        .readonly(true)
                        .bordered(false)
                        .aria_label(TEXT_LABEL)
                        .size_full(),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{line_count, lines_caption};

    #[test]
    fn a_last_line_without_a_break_counts_and_an_empty_text_has_none() {
        assert_eq!(line_count(""), 0);
        assert_eq!(line_count("{"), 1);
        assert_eq!(line_count("{\n"), 1);
        assert_eq!(line_count("{\n}"), 2);
        assert_eq!(line_count("\n\n"), 2);
    }

    #[test]
    fn the_caption_groups_thousands_and_says_line_for_one() {
        assert_eq!(lines_caption(0).as_ref(), "0 lines");
        assert_eq!(lines_caption(1).as_ref(), "1 line");
        assert_eq!(lines_caption(999).as_ref(), "999 lines");
        assert_eq!(lines_caption(1_000).as_ref(), "1,000 lines");
        assert_eq!(lines_caption(10_000).as_ref(), "10,000 lines");
        assert_eq!(lines_caption(1_234_567).as_ref(), "1,234,567 lines");
    }
}
