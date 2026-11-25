//! File tree: an inline filter over a selectable, keyboard-navigable hierarchy.
//!
//! # Use
//! Mount `cx.new(|cx| FileTree::new(nodes, options, window, cx))` under the Kit `Root`.
//! Subscribe to `FileTreeEvent::{Selected, Activated, Toggled}`. Ids must be globally unique.
//! `children: None` means file; `Some(vec![])` is an empty folder. Icons are optional Kit icons.
//! The Kit `ListItem` rows preserve the navigation panel pattern: fixed chevron/icon slots,
//! indentation, selected row and filter above a scrollable list, without its note-domain logic.
//!
//! # Adapt
//! Change labels, indentation or default icons. Filtering is a case-insensitive name substring:
//! only matches and their ancestors remain. Folders are forced open while filtering; clearing
//! restores prior expansion. A hidden selection is retained until movement selects a visible row.
//! Uses List parts rather than TreeState so one plain, testable projection owns filter/navigation.
//!
//! # Keys
//! Click a row to select and focus the list; double-click or Enter activates. Chevron toggles.
//! Up/Down move without wrapping. Left collapses, otherwise selects the parent. Right expands,
//! otherwise selects the first child. While filtering, Left goes to the parent. Tab moves from
//! the filter to the list; Escape clears the filter through the Kit input. Enter in the filter
//! is intentionally not an activation (including the web platform's duplicate input Enter).

use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::list::ListItem;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, h_flex, v_flex,
};
use gpui_kit::{
    AppContext as _, ClickEvent, Context, Entity, EventEmitter, FocusHandle,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, ScrollHandle,
    SharedString, Styled as _, Subscription, Window, div, px,
};
use std::collections::BTreeSet;

const INDENT: f32 = 18.;
const SLOT: f32 = 24.;
const ROW_HEIGHT: f32 = 36.;

#[derive(Clone)]
pub struct Node {
    pub id: u64,
    pub name: SharedString,
    pub children: Option<Vec<Node>>,
    pub icon: Option<IconName>,
}
#[derive(Default)]
pub struct TreeOptions {
    pub expanded: BTreeSet<u64>,
    pub selected: Option<u64>,
    pub query: SharedString,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileTreeEvent {
    Selected(u64),
    Activated(u64),
    Toggled { id: u64, expanded: bool },
}
pub struct VisibleRow<'a> {
    pub node: &'a Node,
    pub depth: usize,
    pub parent: Option<u64>,
    pub expanded: bool,
}

/// Preorder projection; a nonempty query keeps matches and their ancestors, overriding collapse.
pub fn visible_rows<'a>(
    nodes: &'a [Node],
    expanded: &BTreeSet<u64>,
    query: &str,
) -> Vec<VisibleRow<'a>> {
    fn visit<'a>(
        nodes: &'a [Node],
        depth: usize,
        parent: Option<u64>,
        expanded: &BTreeSet<u64>,
        query: &str,
        out: &mut Vec<VisibleRow<'a>>,
    ) {
        for node in nodes {
            let start = out.len();
            let open =
                node.children.is_some() && (!query.is_empty() || expanded.contains(&node.id));
            out.push(VisibleRow {
                node,
                depth,
                parent,
                expanded: open,
            });
            if let Some(children) = node.children.as_ref().filter(|_| open) {
                visit(children, depth + 1, Some(node.id), expanded, query, out);
            }
            if !query.is_empty()
                && out.len() == start + 1
                && !node.name.to_lowercase().contains(query)
            {
                out.truncate(start);
            }
        }
    }
    let mut rows = Vec::new();
    visit(
        nodes,
        0,
        None,
        expanded,
        &query.trim().to_lowercase(),
        &mut rows,
    );
    rows
}
#[derive(Clone, Copy)]
pub enum Movement {
    Next,
    Previous,
    Parent,
    FirstChild,
}
/// No wrap; with no visible selection, Next/Previous choose first/last, structural moves choose first.
pub fn navigate(rows: &[VisibleRow<'_>], selected: Option<u64>, movement: Movement) -> Option<u64> {
    let Some(index) = rows.iter().position(|row| Some(row.node.id) == selected) else {
        return match movement {
            Movement::Previous => rows.last(),
            _ => rows.first(),
        }
        .map(|row| row.node.id);
    };
    let row = &rows[index];
    match movement {
        Movement::Next => rows.get(index + 1).or(Some(row)).map(|row| row.node.id),
        Movement::Previous => Some(rows[index.saturating_sub(1)].node.id),
        Movement::Parent => row.parent.or(Some(row.node.id)),
        Movement::FirstChild => Some(
            rows.get(index + 1)
                .filter(|child| child.parent == Some(row.node.id))
                .unwrap_or(row)
                .node
                .id,
        ),
    }
}

pub struct FileTree {
    nodes: Vec<Node>,
    options: TreeOptions,
    filter: Entity<InputState>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    _filter_events: Subscription,
}
impl EventEmitter<FileTreeEvent> for FileTree {}
impl FileTree {
    pub fn new(
        nodes: Vec<Node>,
        options: TreeOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let filter = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Filter files")
                .clean_on_escape()
                .default_value(options.query.clone())
        });
        let _filter_events = cx.subscribe(&filter, |this, input, event, cx| {
            if let InputEvent::Change = event {
                this.options.query = input.read(cx).value();
                cx.notify();
            }
        });
        Self {
            nodes,
            options,
            filter,
            // The tab stop is the handle's: an element's `tab_index` does not reach a handle it
            // tracks, so Tab from the filter would skip the list.
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            scroll: ScrollHandle::new(),
            _filter_events,
        }
    }
    fn select(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.options.selected != Some(id) {
            self.options.selected = Some(id);
            cx.emit(FileTreeEvent::Selected(id));
        }
        let rows = visible_rows(&self.nodes, &self.options.expanded, &self.options.query);
        if let Some(ix) = rows.iter().position(|row| row.node.id == id) {
            self.scroll.scroll_to_item(ix);
        }
        cx.notify();
    }
    fn toggle(&mut self, id: u64, cx: &mut Context<Self>) {
        if !self.options.query.trim().is_empty() {
            return;
        }
        let expanded = if self.options.expanded.remove(&id) {
            false
        } else {
            self.options.expanded.insert(id);
            true
        };
        cx.emit(FileTreeEvent::Toggled { id, expanded });
        cx.notify();
    }
    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let rows = visible_rows(&self.nodes, &self.options.expanded, &self.options.query);
        let current = rows
            .iter()
            .find(|row| Some(row.node.id) == self.options.selected);
        let filtering = !self.options.query.trim().is_empty();
        let movement = match event.keystroke.key.as_str() {
            "up" => Movement::Previous,
            "down" => Movement::Next,
            "left" | "right" => {
                if let Some(row) = current {
                    let collapse = event.keystroke.key == "left" && row.expanded && !filtering;
                    let expand = event.keystroke.key == "right"
                        && !row.expanded
                        && row.node.children.is_some();
                    if collapse || expand {
                        let id = row.node.id;
                        self.toggle(id, cx);
                        cx.stop_propagation();
                        return;
                    }
                }
                if event.keystroke.key == "left" {
                    Movement::Parent
                } else {
                    Movement::FirstChild
                }
            }
            "enter" => {
                if let Some(row) = current {
                    cx.emit(FileTreeEvent::Activated(row.node.id));
                }
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        if let Some(id) = navigate(&rows, self.options.selected, movement) {
            self.select(id, cx);
        }
        cx.stop_propagation();
    }
}
impl Render for FileTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = visible_rows(&self.nodes, &self.options.expanded, &self.options.query);
        let filtering = !self.options.query.trim().is_empty();
        let muted = cx.theme().muted_foreground;
        let list = v_flex()
            .id("file-tree-rows")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .children(rows.iter().enumerate().map(|(ix, row)| {
                let id = row.node.id;
                let folder = row.node.children.is_some();
                let fallback = match (folder, row.expanded) {
                    (true, true) => IconName::FolderOpen,
                    (true, false) => IconName::FolderClosed,
                    _ => IconName::FileText,
                };
                let icon = row.node.icon.clone().unwrap_or(fallback);
                let chevron = folder.then(|| {
                    Button::new(("tree-toggle", ix))
                        .ghost()
                        .xsmall()
                        .tab_stop(false)
                        .icon(if row.expanded {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .tooltip(if filtering {
                            "Expanded by filter"
                        } else {
                            "Expand / collapse folder"
                        })
                        .disabled(filtering)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            window.focus(&this.focus, cx);
                            this.toggle(id, cx);
                        }))
                });
                ListItem::new(("tree-row", ix))
                    .h(px(ROW_HEIGHT))
                    .flex_shrink_0()
                    .pl(px(row.depth as f32 * INDENT))
                    .pr_2()
                    .text_sm()
                    .selected(self.options.selected == Some(id))
                    .child(
                        h_flex()
                            .gap_2()
                            .child(div().w(px(SLOT)).flex_shrink_0().children(chevron))
                            .child(Icon::new(icon).small().text_color(muted))
                            .child(div().truncate().child(row.node.name.clone())),
                    )
                    .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                        window.focus(&this.focus, cx);
                        this.select(id, cx);
                        if event.click_count() == 2 {
                            cx.emit(FileTreeEvent::Activated(id));
                        }
                    }))
            }))
            // In the list's place, not below its empty space.
            .children(
                rows.is_empty()
                    .then(|| div().text_sm().text_color(muted).child("No matching files")),
            );
        v_flex()
            .size_full()
            .gap_3()
            .child(
                Input::new(&self.filter)
                    .cleanable(true)
                    .prefix(Icon::new(IconName::Search).small())
                    .aria_label("Filter files"),
            )
            .child(div().text_xs().text_color(muted).child(if filtering {
                "Matches and their ancestors · expanded"
            } else {
                "Files · use arrow keys to navigate"
            }))
            .child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::{Movement, Node, navigate, visible_rows};
    use std::collections::BTreeSet;
    fn node(id: u64, name: &str, children: Option<Vec<Node>>) -> Node {
        Node {
            id,
            name: name.to_owned().into(),
            children,
            icon: None,
        }
    }
    fn tree() -> Vec<Node> {
        vec![
            node(
                1,
                "src",
                Some(vec![
                    node(2, "ui", Some(vec![node(3, "Button.rs", None)])),
                    node(4, "lib.rs", None),
                ]),
            ),
            node(5, "Empty", Some(vec![])),
            node(6, "README", None),
        ]
    }
    #[test]
    fn preorder_depth_and_collapsed_folders() {
        let tree = tree();
        let rows = visible_rows(&tree, &BTreeSet::from([1]), "");
        assert_eq!(
            rows.iter()
                .map(|r| (r.node.id, r.depth))
                .collect::<Vec<_>>(),
            [(1, 0), (2, 1), (4, 1), (5, 0), (6, 0)]
        );
        assert!(!rows[1].expanded);
        assert!(rows[0].expanded);
    }
    #[test]
    fn filter_keeps_and_expands_ancestors_without_changing_expansion() {
        let tree = tree();
        let expanded = BTreeSet::new();
        let rows = visible_rows(&tree, &expanded, " bUtToN ");
        assert_eq!(
            rows.iter()
                .map(|r| (r.node.id, r.depth))
                .collect::<Vec<_>>(),
            [(1, 0), (2, 1), (3, 2)]
        );
        assert!(rows[0].expanded && rows[1].expanded);
        assert!(expanded.is_empty());
        assert_eq!(visible_rows(&tree, &expanded, "").len(), 3);
        assert_eq!(visible_rows(&tree, &expanded, "Empty")[0].node.id, 5);
        assert!(visible_rows(&tree, &expanded, "absent").is_empty());
    }
    #[test]
    fn navigation_uses_visible_order_and_structural_links() {
        let tree = tree();
        let rows = visible_rows(&tree, &BTreeSet::from([1, 2]), "");
        for (id, movement, expected) in [
            (None, Movement::Next, 1),
            (None, Movement::Previous, 6),
            (Some(3), Movement::Previous, 2),
            (Some(3), Movement::Next, 4),
            (Some(3), Movement::Parent, 2),
            (Some(2), Movement::FirstChild, 3),
            (Some(4), Movement::FirstChild, 4),
            (Some(1), Movement::Parent, 1),
            (Some(6), Movement::Next, 6),
            (Some(1), Movement::Previous, 1),
        ] {
            assert_eq!(navigate(&rows, id, movement), Some(expected));
        }
        assert_eq!(navigate(&[], None, Movement::Next), None);
        assert_eq!(
            navigate(
                &visible_rows(&tree, &BTreeSet::new(), ""),
                Some(3),
                Movement::Next
            ),
            Some(1)
        );
    }
}
