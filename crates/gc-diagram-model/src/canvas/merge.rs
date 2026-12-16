use std::collections::HashSet;

use super::{Canvas, Item};

impl Canvas {
    /// Rebase edits made against `expected` onto `current`, preserving stacking order.
    /// Return the merged JSON only if all changes are compatible and still form a valid board.
    pub fn rebase(self, expected: &str, current: &str) -> Option<String> {
        let base = Self::parse(expected).ok()?;
        let mut latest = Self::parse(current).ok()?;
        // Extension metadata has no specified merge semantics. Retain the current values,
        // including raw JSON number precision, and reject local changes to them.
        if !self
            .extra
            .iter()
            .map(|(k, v)| (k, v.get()))
            .eq(base.extra.iter().map(|(k, v)| (k, v.get())))
        {
            return None;
        }
        merge_items(&base.nodes, &mut latest.nodes, self.nodes)?;
        merge_items(&base.edges, &mut latest.edges, self.edges)?;
        // Individually disjoint edits can still dangle an edge or exceed a document limit.
        latest.indexed().ok()?.json().ok()
    }
}

/// Keep array order (node stacking order), merging insertions in each gap current-first.
/// A concurrent reorder, delete-vs-update, or two different edits to one ID conflicts.
fn merge_items(
    base: &Option<Vec<Item>>,
    latest: &mut Option<Vec<Item>>,
    proposed: Option<Vec<Item>>,
) -> Option<()> {
    if &proposed == base || *latest == proposed {
        return Some(());
    }
    if latest == base {
        *latest = proposed;
        return Some(());
    }
    let base = base.as_deref().unwrap_or_default();
    let ids: HashSet<_> = base.iter().map(|item| item.text("id")).collect();
    let mut theirs = latest.take().unwrap_or_default().into_iter().peekable();
    let mut ours = proposed.unwrap_or_default().into_iter().peekable();
    let mut out = Vec::with_capacity(theirs.len().max(ours.len()));
    let added = |item: &Item| !ids.contains(item.text("id"));
    for original in base {
        while let Some(item) = theirs.next_if(added) {
            out.push(item);
        }
        while let Some(item) = ours.next_if(added) {
            out.push(item);
        }
        let same_id = |item: &Item| item.text("id") == original.text("id");
        let current = theirs.next_if(same_id);
        let local = ours.next_if(same_id);
        if local.as_ref() == Some(original) {
            out.extend(current);
        } else if current.as_ref() == Some(original) || current == local {
            out.extend(local);
        } else {
            return None;
        }
    }
    for item in theirs.chain(ours) {
        if !added(&item) {
            return None;
        }
        out.push(item);
    }
    *latest = Some(out);
    Some(())
}
