use std::ops::Range;

use gpui_kit::base::SelectableText;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    App, Div, HighlightStyle, Hsla, Role, SharedString, Stateful, StrikethroughStyle, div,
    prelude::*, px,
};

use crate::{DiffLineKind, content, hunks};

/// A retained, selectable comparison for a dialog, message or other scrolling parent.
/// Unlike a patch viewer, this has no scroll or focus controls of its own. Build it
/// when the input changes and call [`Self::render`] with a stable ID on each draw.
///
/// ```
/// use gc_diff::DiffText;
/// use gpui_kit::{App, IntoElement};
///
/// fn review(diff: &DiffText, cx: &App) -> impl IntoElement {
///     diff.render("review.changes", cx)
/// }
/// let diff = DiffText::review("old\n", "new", 3);
/// assert!(diff.text().contains("Removed final newline"));
/// ```
pub struct DiffText {
    text: SharedString,
    changes: Vec<(Range<usize>, DiffLineKind)>,
    card: bool,
}

impl DiffText {
    /// Unified hunks with words as well as signs to distinguish the two sides.
    pub fn review(before: &str, after: &str, context: usize) -> Self {
        let mut text = String::new();
        let mut changes = Vec::new();
        hunks(before, after, context, |hunk| {
            text.push_str(&hunk.header());
            text.push('\n');
            hunk.chunks(|kind, _, lines| {
                let prefix = match kind {
                    DiffLineKind::Added => "+ Added   │ ",
                    DiffLineKind::Removed => "− Removed │ ",
                    DiffLineKind::Context => "          │ ",
                    DiffLineKind::Hunk => unreachable!(),
                };
                for &line in lines {
                    let start = text.len();
                    text.push_str(prefix);
                    text.push_str(content(line));
                    if kind != DiffLineKind::Context {
                        changes.push((start..text.len(), kind));
                    }
                    text.push('\n');
                }
            });
        });
        Self::finish(before, after, text, changes, false)
    }

    /// The entire old fragment (struck through), followed by the entire replacement.
    /// No alignment or context elision: both fragments may start midway through a line.
    pub fn card(before: &str, after: &str) -> Self {
        let mut text = String::with_capacity(before.len() + after.len());
        let mut changes = Vec::new();
        for (source, sign, kind) in [
            (before, "− ", DiffLineKind::Removed),
            (after, "+ ", DiffLineKind::Added),
        ] {
            let start = text.len();
            for line in source.split_terminator('\n') {
                text.push_str(sign);
                text.push_str(line);
                text.push('\n');
            }
            if start < text.len() {
                changes.push((start..text.len() - 1, kind));
            }
        }
        Self::finish(before, after, text, changes, true)
    }

    fn finish(
        before: &str,
        after: &str,
        mut text: String,
        mut changes: Vec<(Range<usize>, DiffLineKind)>,
        card: bool,
    ) -> Self {
        // An inserted or deleted fragment has no opposite end to compare, and
        // its trailing LF says nothing about the containing document's final LF.
        if (!card || (!before.is_empty() && !after.is_empty()))
            && before.ends_with('\n') != after.ends_with('\n')
        {
            let start = text.len();
            let (label, kind) = match (card, after.ends_with('\n')) {
                (true, true) => ("+ Replacement ends with a newline", DiffLineKind::Added),
                (true, false) => ("− Original ends with a newline", DiffLineKind::Removed),
                (false, true) => ("+ Added final newline", DiffLineKind::Added),
                (false, false) => ("− Removed final newline", DiffLineKind::Removed),
            };
            text.push_str(label);
            changes.push((start..text.len(), kind));
        } else if text.is_empty() {
            text.push_str("No text changes");
        } else if card {
            text.pop();
        }
        Self {
            text: text.into(),
            changes,
            card,
        }
    }

    /// The literal text shown to the reader, including labels and signs.
    pub fn text(&self) -> &str {
        &self.text
    }

    fn highlights(
        &self,
        added: Hsla,
        removed: Hsla,
    ) -> impl Iterator<Item = (Range<usize>, HighlightStyle)> {
        self.changes.iter().map(move |(range, kind)| {
            let deleted = *kind == DiffLineKind::Removed;
            let style = HighlightStyle {
                background_color: Some(if deleted { removed } else { added }),
                strikethrough: (self.card && deleted).then_some(StrikethroughStyle {
                    thickness: px(1.),
                    color: None,
                }),
                ..Default::default()
            };
            (range.clone(), style)
        })
    }

    /// The ID identifies the selection and the accessibility label. The surrounding
    /// Kit root provides window-scoped drag selection and copy, including in dialogs.
    pub fn render(&self, id: impl Into<SharedString>, cx: &App) -> Stateful<Div> {
        let id = id.into();
        let theme = cx.theme();
        let opacity = if self.card { 0.14 } else { 0.16 };
        let highlights = self.highlights(
            theme.success.opacity(opacity),
            theme.danger.opacity(opacity),
        );
        let container = div()
            .id(id.clone())
            .role(Role::Label)
            .accessibility_id(id)
            .aria_label(self.text.clone())
            .w_full()
            .min_w_0()
            .font_family(theme.mono_font_family.clone())
            .text_xs()
            .child(SelectableText::new("content", self.text.clone()).highlights(highlights));
        if self.card {
            container
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .px_2()
                .py_1()
        } else {
            container.bg(theme.muted).p_2().rounded_md()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DiffText;
    use gpui_kit::hsla;

    #[test]
    fn diff_distinguishes_markdown_context_additions_deletions_and_final_newline() {
        let rendered = DiffText::review("---\ntitle: Old\n---\n", "---\ntitle: New\n---\n", 3);
        let text = rendered.text;
        assert_eq!(
            &text[rendered.changes[0].0.clone()],
            "− Removed │ title: Old"
        );
        assert_eq!(
            &text[rendered.changes[1].0.clone()],
            "+ Added   │ title: New"
        );
        assert!(text.contains("          │ ---"));
        assert!(
            DiffText::review("same\n", "same", 3)
                .text()
                .contains("Removed final newline")
        );
        let created = DiffText::review("", "First\n\nLast", 3).text;
        assert_eq!(created.matches("+ Added   │").count(), 3);
        assert!(!created.contains("Removed"));
    }

    #[test]
    fn added_and_removed_lines_carry_highlights() {
        let diff = DiffText::review("kept\nold line\n\n", "kept\nnew line\n\n", 3);
        let (added, removed) = (hsla(0.3, 0.5, 0.5, 1.), hsla(0.0, 0.5, 0.5, 1.));
        let tinted: Vec<_> = diff
            .highlights(added, removed)
            .map(|(range, style)| (&diff.text()[range], style.background_color))
            .collect();
        assert_eq!(
            tinted,
            [
                ("− Removed │ old line", Some(removed)),
                ("+ Added   │ new line", Some(added))
            ]
        );
    }

    #[test]
    fn fragment_cards_preserve_trailing_blank_rows_and_literal_markup() {
        let card = DiffText::card("```\n[x](file:///a)\n\n", "````\n<img src='x'>\n終");
        assert_eq!(
            card.text(),
            "− ```\n− [x](file:///a)\n− \n+ ````\n+ <img src='x'>\n+ 終\n− Original ends with a newline"
        );
        assert_eq!(DiffText::card("", "\n").text(), "+ ");
        assert_eq!(DiffText::card("", "\n\ntext\n").text(), "+ \n+ \n+ text");
        assert_eq!(DiffText::card("gone\n", "").text(), "− gone");
    }
}
