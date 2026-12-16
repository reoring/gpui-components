//! Line comparisons for plain text. Disable default features for the platform-neutral
//! model alone. With `ui`, use `DiffView` for a virtualized comparison, or `DiffText`
//! inside an existing scroll container. Neither interprets the input as Markdown.
//!
//! ```
//! use gc_diff::{DiffLineKind, unified_diff};
//! let lines = unified_diff("one\ntwo\n", "one\nthree\n", 3);
//! assert_eq!(lines[2].kind, DiffLineKind::Removed);
//! assert_eq!(lines[3].text, "three");
//! ```
#![forbid(unsafe_code)]

use std::ops::Range;

use serde::{Deserialize, Serialize};
use similar::{Algorithm, DiffOp, DiffTag, capture_diff_slices, group_diff_ops};

#[cfg(feature = "ui")]
mod text;
#[cfg(feature = "ui")]
mod view;
#[cfg(feature = "ui")]
pub use text::DiffText;
#[cfg(feature = "ui")]
pub use view::DiffView;

/// What a line of a unified diff is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffLineKind {
    /// `@@ -start,len +start,len @@`.
    Hunk,
    Context,
    /// Only in the old text.
    Removed,
    /// Only in the new text.
    Added,
}

/// One line of a unified diff, without its `+`/`-`/` ` marker and newline.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub text: String,
}

/// Line diff of `old` → `new` with `context` unchanged lines around each change;
/// empty when the texts are equal. A final LF participates in comparison but is
/// not part of the returned line text.
pub fn unified_diff(old: &str, new: &str, context: usize) -> Vec<DiffLine> {
    let mut out = Vec::new();
    hunks(old, new, context, |hunk| {
        out.push(DiffLine {
            kind: DiffLineKind::Hunk,
            text: hunk.header(),
        });
        hunk.chunks(|kind, _, lines| {
            out.extend(lines.iter().map(|&line| DiffLine {
                kind,
                text: content(line).to_owned(),
            }));
        });
    });
    out
}

fn content(line: &str) -> &str {
    line.strip_suffix('\n').unwrap_or(line)
}

/// Iterate borrowed slices so the views can keep line endings and source positions
/// without allocating a second, owned line model or parsing formatted markers.
struct Hunk<'a> {
    old: Range<usize>,
    new: Range<usize>,
    old_lines: &'a [&'a str],
    new_lines: &'a [&'a str],
    ops: &'a [DiffOp],
}

impl Hunk<'_> {
    fn header(&self) -> String {
        format!(
            "@@ -{},{} +{},{} @@",
            self.old.start + 1,
            self.old.len(),
            self.new.start + 1,
            self.new.len(),
        )
    }

    fn chunks(&self, mut emit: impl FnMut(DiffLineKind, Range<usize>, &[&str])) {
        for op in self.ops {
            let old = op.old_range();
            let new = op.new_range();
            if op.tag() == DiffTag::Equal {
                emit(DiffLineKind::Context, old.clone(), &self.old_lines[old]);
            } else {
                if !old.is_empty() {
                    emit(DiffLineKind::Removed, old.clone(), &self.old_lines[old]);
                }
                if !new.is_empty() {
                    emit(DiffLineKind::Added, new.clone(), &self.new_lines[new]);
                }
            }
        }
    }
}

fn hunks(old: &str, new: &str, context: usize, mut emit: impl FnMut(Hunk<'_>)) {
    if old == new {
        return;
    }
    let old_lines: Vec<&str> = old.split_inclusive('\n').collect();
    let new_lines: Vec<&str> = new.split_inclusive('\n').collect();
    let ops = capture_diff_slices(Algorithm::Myers, &old_lines, &new_lines);
    // A whole-document context need never exceed the longest side. In particular
    // `usize::MAX` must not overflow the grouping algorithm's doubled radius.
    let context = context.min(old_lines.len().max(new_lines.len()));
    for group in group_diff_ops(ops, context) {
        let (Some(first), Some(last)) = (group.first(), group.last()) else {
            continue;
        };
        emit(Hunk {
            old: first.old_range().start..last.old_range().end,
            new: first.new_range().start..last.new_range().end,
            old_lines: &old_lines,
            new_lines: &new_lines,
            ops: &group,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{DiffLineKind::*, unified_diff};

    #[test]
    fn full_context_preserves_blank_lines_and_detects_the_last_lf() {
        let lines = unified_diff("α\n\n終\n", "α\n\n終", usize::MAX);
        let rows: Vec<_> = lines
            .iter()
            .map(|line| (line.kind, line.text.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                (Hunk, "@@ -1,3 +1,3 @@"),
                (Context, "α"),
                (Context, ""),
                (Removed, "終"),
                (Added, "終")
            ]
        );
    }
}
