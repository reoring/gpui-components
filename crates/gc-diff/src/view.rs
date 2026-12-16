use std::fmt::Write as _;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::diff::{
    Diff, DiffDecoration, DiffFile, DiffLineRange, DiffParseError, DiffSide, DiffState,
};
use gpui_kit::{App, AppContext as _, Entity, Hsla, SharedString};

use crate::{DiffLineKind, hunks};

/// A comparison with its own virtualized scroll viewport, keyboard navigation and
/// source selection. Retain this across frames; construct a new one for new input.
/// The returned Kit `Diff` accepts the usual style, wrapping and event builders.
///
/// ```no_run
/// use gc_diff::DiffView;
/// use gpui_kit::{prelude::*, Window};
///
/// struct Compare(DiffView);
/// impl Render for Compare {
///     fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
///         self.0.render(cx).size_full()
///     }
/// }
///
/// fn compare(cx: &mut gpui_kit::App) -> Compare {
///     Compare(DiffView::new("before\n", "after", 3, cx).unwrap())
/// }
/// ```
pub struct DiffView {
    state: Entity<DiffState>,
    changed: Vec<DiffLineRange>,
    #[cfg(feature = "syntax")]
    palette: Option<gc_syntax::Palette>,
}

impl DiffView {
    /// Build a literal comparison. `context` is the number of unchanged lines on
    /// each side of a change. Both inputs are text, never patch or markup syntax.
    pub fn new(
        before: &str,
        after: &str,
        context: usize,
        cx: &mut App,
    ) -> Result<Self, DiffParseError> {
        Self::build(before, after, context, "text".into(), cx)
    }

    /// As [`Self::new`], coloring each side of each hunk in the specified language.
    /// No link, image or markup handlers are installed, even for Markdown or HTML.
    #[cfg(feature = "syntax")]
    pub fn code(
        before: &str,
        after: &str,
        context: usize,
        language: impl Into<SharedString>,
        cx: &mut App,
    ) -> Result<Self, DiffParseError> {
        Self::build(before, after, context, language.into(), cx)
    }

    fn build(
        before: &str,
        after: &str,
        context: usize,
        language: SharedString,
        cx: &mut App,
    ) -> Result<Self, DiffParseError> {
        let patch = Patch::new(before, after, context);
        let files = DiffFile::parse(&patch.text)?
            .into_iter()
            .map(|file| file.with_language(language.clone()));
        let state = cx.new(|cx| {
            DiffState::new(files, cx)
                .with_context_lines(None)
                .with_inline_unit(None)
        });
        Ok(Self {
            state,
            changed: patch.changed,
            #[cfg(feature = "syntax")]
            palette: None,
        })
    }

    /// Whether the texts were identical, including the final line ending.
    pub fn is_empty(&self) -> bool {
        self.changed.is_empty()
    }

    /// Access Kit's source selection, scroll commands and diff events.
    pub fn state(&self) -> &Entity<DiffState> {
        &self.state
    }

    /// Render using this window's theme. Put the viewer in a bounded container.
    pub fn render(&mut self, cx: &mut App) -> Diff {
        let theme = cx.theme();
        self.render_tinted(theme.success.opacity(0.32), theme.danger.opacity(0.32), cx)
    }

    /// Match a host's existing line tints, resolved during the current window's draw.
    pub fn render_tinted(&mut self, added: Hsla, removed: Hsla, _cx: &mut App) -> Diff {
        #[cfg(feature = "syntax")]
        if self
            .state
            .read(_cx)
            .files()
            .first()
            .is_some_and(|file| file.language().as_str() != "text")
        {
            let palette = gc_syntax::Palette::from_theme(_cx.theme());
            if self.palette != Some(palette) {
                self.palette = Some(palette);
                self.state.update(_cx, |state, cx| {
                    state.set_syntax_highlighter(
                        move |language, code| palette.highlights(language, code),
                        cx,
                    );
                });
            }
        }
        Diff::new(&self.state)
            .header_visible(false)
            .line_number(false)
            .change_background(false)
            .decorations(self.changed.iter().map(|range| {
                let tint = match range.side() {
                    DiffSide::Original => removed,
                    DiffSide::Modified => added,
                };
                DiffDecoration::new(range.clone()).with_background(tint)
            }))
    }
}

/// Kit accepts unified patches rather than old/new buffers. Keep the path constant
/// and put *every* user line behind its own marker inside an exact-count hunk. This
/// also preserves a source line that itself looks like a file header or EOF marker.
#[derive(Default)]
struct Patch {
    text: String,
    changed: Vec<DiffLineRange>,
}

impl Patch {
    fn new(before: &str, after: &str, context: usize) -> Self {
        let mut patch = Self::default();
        hunks(before, after, context, |hunk| {
            if patch.text.is_empty() {
                patch.text.push_str("--- a/source\n+++ b/source\n");
            }
            // An empty side in a patch points to the line *before* the insertion.
            writeln!(
                patch.text,
                "@@ -{},{} +{},{} @@",
                hunk.old.start + usize::from(!hunk.old.is_empty()),
                hunk.old.len(),
                hunk.new.start + usize::from(!hunk.new.is_empty()),
                hunk.new.len(),
            )
            .unwrap();
            hunk.chunks(|kind, range, lines| {
                let (marker, side) = match kind {
                    DiffLineKind::Context => (' ', None),
                    DiffLineKind::Removed => ('-', Some(DiffSide::Original)),
                    DiffLineKind::Added => ('+', Some(DiffSide::Modified)),
                    DiffLineKind::Hunk => unreachable!(),
                };
                if let Some(side) = side {
                    patch.changed.push(DiffLineRange::new(
                        "source",
                        side,
                        range.start + 1,
                        range.end,
                    ));
                }
                for line in lines {
                    patch.text.push(marker);
                    patch.text.push_str(line);
                    if !line.ends_with('\n') {
                        patch.text.push_str("\n\\ No newline at end of file\n");
                    }
                }
            });
        });
        patch
    }
}

#[cfg(test)]
mod tests {
    use super::{DiffFile, DiffSide, Patch};

    #[test]
    fn patch_markers_and_backtick_runs_are_literal_source() {
        let patch = Patch::new(
            "-- old\n```\n[click](https://example.org)\n\\ No newline at end of file\n",
            "++ new\n``````\n![img](file:///x)\n@@ -1,1 +1,1 @@",
            3,
        );
        let files = DiffFile::parse(&patch.text).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!((files[0].deletions(), files[0].additions()), (4, 4));
        assert!(
            patch
                .text
                .contains("-```\n-[click](https://example.org)\n-\\ No newline at end of file\n")
        );
        assert!(patch.text.ends_with(
            "+``````\n+![img](file:///x)\n+@@ -1,1 +1,1 @@\n\\ No newline at end of file\n"
        ));
    }

    #[test]
    fn change_tints_exclude_context_across_separate_hunks() {
        let patch = Patch::new("a\nb\nc\nd\ne\nf\n", "a\nB\nc\nd\ne\nf\ng\n", 1);
        let ranges: Vec<_> = patch
            .changed
            .iter()
            .map(|r| (r.side(), r.start(), r.end()))
            .collect();
        assert_eq!(
            ranges,
            [
                (DiffSide::Original, 2, 2),
                (DiffSide::Modified, 2, 2),
                (DiffSide::Modified, 7, 7)
            ]
        );
        assert_eq!(DiffFile::parse(&patch.text).unwrap()[0].additions(), 2);
    }

    #[test]
    fn final_newline_only_and_empty_sides_survive_patch_conversion() {
        for (before, after, expected) in [
            (
                "same\n",
                "same",
                "-same\n+same\n\\ No newline at end of file\n",
            ),
            (
                "same",
                "same\n",
                "-same\n\\ No newline at end of file\n+same\n",
            ),
            ("", "\n", "@@ -0,0 +1,1 @@\n+\n"),
            (
                "a",
                "",
                "@@ -1,1 +0,0 @@\n-a\n\\ No newline at end of file\n",
            ),
        ] {
            let patch = Patch::new(before, after, 0);
            assert!(patch.text.ends_with(expected));
            assert!(DiffFile::parse(&patch.text).unwrap()[0].has_changes());
        }
    }
}
