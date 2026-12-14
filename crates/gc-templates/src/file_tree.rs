//! File tree: an inline filter over a selectable, keyboard-navigable hierarchy of folders and
//! files, drawn as a virtualised list so a tree of thousands of rows draws only those in view.
//!
//! # Use
//! Mount `cx.new(|cx| FileTree::new(nodes, options, window, cx))` under the Kit `Root`, inside a
//! parent with a definite height (a sidebar column, a panel of the `app-shell` template).
//! Subscribe to `FileTreeEvent::{Selected, Activated, Toggled}`. Ids must be globally unique.
//! `children: None` means file; `Some(vec![])` is an empty folder. Icons are optional Kit icons.
//!
//! # Adapt
//! - Rows: one height, `ROW_HEIGHT`, in a `uniform_list`; `INDENT` per level after `ROW_INSET`,
//!   a `CHEVRON_SLOT` that folders fill and files leave empty so names align, icons of
//!   `ICON_SIZE`, names of `ROW_TEXT` rems cut at their end (the tooltip and the accessible name
//!   keep them whole). Change the labels (`FILTER_LABEL`, `LIST_LABEL`, `NO_MATCH`) or the default
//!   icons in [`fallback_icon`].
//! - Colours are the sidebar's, by role. The selected row takes the sidebar accent for its fill,
//!   its name and its icon, and a semibold weight, switched together with its accessible
//!   selected state; the Kit `ListItem` selection is not used, so no second fill stacks on it.
//!   Folders read in medium weight. A row under the pointer gets a faint wash of the sidebar's
//!   text colour (`HOVER_OPACITY`), never the accent. The keyboard focus is a separate `ring`
//!   outline on the selected row, drawn while the list has focus.
//! - Filtering is a case-insensitive name substring: only matches and their ancestors remain.
//!   Folders are forced open while filtering; clearing restores prior expansion. A hidden
//!   selection is retained until movement selects a visible row. One plain, testable projection
//!   ([`visible_rows`], [`navigate`]) owns filter and navigation rather than the Kit `TreeState`.
//! - Accessibility: the list is a `tree` named `LIST_LABEL`; each row a `treeitem` named by its
//!   node, with its level, its selected state and, for a folder, its expanded state, under the
//!   stable id `file-tree.node.<id>`. A folder answers an assistive technology's Expand and
//!   Collapse ([`expand_action`]); the selected row is reported as the focused node while the
//!   list has focus.
//!
//! # Keys
//! Click a row to select and focus the list; double-click or Enter activates. The chevron
//! toggles. Up/Down move without wrapping. Left collapses, otherwise selects the parent. Right
//! expands, otherwise selects the first child. While filtering, Left goes to the parent. Tab moves
//! from the filter to the list; Escape clears the filter through the Kit input. Enter in the
//! filter is intentionally not an activation (including the web platform's duplicate input Enter).

use std::collections::BTreeSet;
use std::ops::Range;

use gpui_kit::accesskit::Action;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle,
    FontWeight, Hsla, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Pixels, Render, Role, ScrollStrategy, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, UniformListScrollHandle, Window, div, px, rems, uniform_list,
};

const ROW_HEIGHT: f32 = 27.;
/// The room before a top-level row's chevron and after a row's name.
const ROW_INSET: f32 = 6.;
const INDENT: f32 = 16.;
/// The chevron's column: a folder's toggle target, empty in a file's row.
const CHEVRON_SLOT: f32 = 16.;
const ICON_SIZE: f32 = 15.;
/// Names, in rems: 13 px at the Kit's 16 px rem.
const ROW_TEXT: f32 = 0.8125;
/// How much of the sidebar's text colour washes a row under the pointer.
const HOVER_OPACITY: f32 = 0.06;
/// How much of the muted colour a chevron keeps while the filter holds its folder open.
const HELD_OPEN_OPACITY: f32 = 0.5;
const FILTER_LABEL: &str = "Filter files";
const LIST_LABEL: &str = "Files";
const NO_MATCH: &str = "No matching files";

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

/// The icon of a node that names none: an open or a closed folder, or a document.
pub fn fallback_icon(folder: bool, expanded: bool) -> IconName {
    match (folder, expanded) {
        (true, true) => IconName::FolderOpen,
        (true, false) => IconName::FolderClosed,
        (false, _) => IconName::FileText,
    }
}

/// The action an assistive technology may take on a row: a folder expands or collapses, except
/// while the filter holds every folder open; a file has none.
pub fn expand_action(folder: bool, expanded: bool, filtering: bool) -> Option<Action> {
    match (folder && !filtering, expanded) {
        (false, _) => None,
        (true, true) => Some(Action::Collapse),
        (true, false) => Some(Action::Expand),
    }
}

/// A visible row as drawn: [`visible_rows`] owned, rebuilt when the expansion or the filter
/// changes rather than every frame.
struct Row {
    id: u64,
    depth: usize,
    folder: bool,
    expanded: bool,
    name: SharedString,
    icon: Option<IconName>,
}

pub struct FileTree {
    nodes: Vec<Node>,
    options: TreeOptions,
    rows: Vec<Row>,
    filter: Entity<InputState>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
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
                .placeholder(FILTER_LABEL)
                .clean_on_escape()
                .default_value(options.query.clone())
        });
        let _filter_events = cx.subscribe(&filter, |this, input, event, cx| {
            if let InputEvent::Change = event {
                this.options.query = input.read(cx).value();
                this.refresh(cx);
            }
        });
        let mut tree = Self {
            nodes,
            options,
            rows: Vec::new(),
            filter,
            // The tab stop is the handle's: an element's `tab_index` does not reach a handle it
            // tracks, so Tab from the filter would skip the list.
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            scroll: UniformListScrollHandle::new(),
            _filter_events,
        };
        tree.rows = tree.project();
        tree
    }
    fn project(&self) -> Vec<Row> {
        visible_rows(&self.nodes, &self.options.expanded, &self.options.query)
            .into_iter()
            .map(|row| Row {
                id: row.node.id,
                depth: row.depth,
                folder: row.node.children.is_some(),
                expanded: row.expanded,
                name: row.node.name.clone(),
                icon: row.node.icon.clone(),
            })
            .collect()
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.rows = self.project();
        cx.notify();
    }
    fn filtering(&self) -> bool {
        !self.options.query.trim().is_empty()
    }
    fn select(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.options.selected != Some(id) {
            self.options.selected = Some(id);
            cx.emit(FileTreeEvent::Selected(id));
        }
        if let Some(ix) = self.rows.iter().position(|row| row.id == id) {
            self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
        }
        cx.notify();
    }
    fn toggle(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.filtering() {
            return;
        }
        let expanded = if self.options.expanded.remove(&id) {
            false
        } else {
            self.options.expanded.insert(id);
            true
        };
        cx.emit(FileTreeEvent::Toggled { id, expanded });
        self.refresh(cx);
    }
    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let rows = visible_rows(&self.nodes, &self.options.expanded, &self.options.query);
        let current = rows
            .iter()
            .find(|row| Some(row.node.id) == self.options.selected);
        let filtering = self.filtering();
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
    fn render_rows(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let focused = self.focus.is_focused(window);
        range
            .filter(|&ix| ix < self.rows.len())
            .map(|ix| self.render_row(ix, focused, cx))
            .collect()
    }
    fn render_row(&self, ix: usize, focused: bool, cx: &mut Context<Self>) -> AnyElement {
        let row = &self.rows[ix];
        let id = row.id;
        let selected = self.options.selected == Some(id);
        let filtering = self.filtering();
        let theme = cx.theme();
        let (radius, ring, hover) = (
            theme.radius,
            theme.ring,
            theme.sidebar_foreground.opacity(HOVER_OPACITY),
        );
        let (fill, text, icon_color) = if selected {
            let accent = theme.sidebar_accent_foreground;
            (Some(theme.sidebar_accent), accent, accent)
        } else {
            (None, theme.sidebar_foreground, theme.muted_foreground)
        };
        let weight = if selected {
            FontWeight::SEMIBOLD
        } else if row.folder {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        };
        let chevron_color = if filtering {
            theme.muted_foreground.opacity(HELD_OPEN_OPACITY)
        } else {
            icon_color
        };
        let icon = row
            .icon
            .clone()
            .unwrap_or_else(|| fallback_icon(row.folder, row.expanded));
        let chevron = row.folder.then(|| {
            let chevron = if row.expanded {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            };
            div()
                .id(("file-tree-toggle", ix))
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(Icon::new(chevron).xsmall().text_color(chevron_color))
                .tooltip(move |window, cx| {
                    let tip = if filtering {
                        "Expanded by filter"
                    } else {
                        "Expand / collapse folder"
                    };
                    Tooltip::new(tip).build(window, cx)
                })
                .when(!filtering, |chevron| {
                    chevron.on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        // The row underneath would select otherwise.
                        cx.stop_propagation();
                        window.focus(&this.focus, cx);
                        this.toggle(id, cx);
                    }))
                })
        });
        let name = row.name.clone();
        let tree = cx.entity().downgrade();
        h_flex()
            .id(("file-tree-row", ix))
            .role(Role::TreeItem)
            .accessibility_id(SharedString::from(format!("file-tree.node.{id}")))
            .aria_label(row.name.clone())
            .aria_level(row.depth + 1)
            .aria_selected(selected)
            .when(row.folder, |el| el.aria_expanded(row.expanded))
            .when(selected, |el| el.aria_active_descendant())
            .when_some(
                expand_action(row.folder, row.expanded, filtering),
                |el, action| {
                    el.on_a11y_action(action, move |_, _, cx| {
                        tree.update(cx, |this, cx| this.toggle(id, cx)).ok();
                    })
                },
            )
            .relative()
            .w_full()
            .h(px(ROW_HEIGHT))
            .flex_shrink_0()
            .pl(px(ROW_INSET + row.depth as f32 * INDENT))
            .pr(px(ROW_INSET))
            .gap_1p5()
            .rounded(radius)
            .text_size(rems(ROW_TEXT))
            .font_weight(weight)
            .text_color(text)
            .cursor_pointer()
            .map(|el| match fill {
                Some(fill) => el.bg(fill),
                None => el.hover(move |el| el.bg(hover)),
            })
            .child(
                div()
                    .w(px(CHEVRON_SLOT))
                    .h_full()
                    .flex_shrink_0()
                    .children(chevron),
            )
            .child(
                Icon::new(icon)
                    .with_size(px(ICON_SIZE))
                    .text_color(icon_color),
            )
            .child(
                div()
                    .id(("file-tree-name", ix))
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(row.name.clone())
                    .tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx)),
            )
            .when(selected && focused, |el| el.child(focus_ring(radius, ring)))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                window.focus(&this.focus, cx);
                this.select(id, cx);
                if event.click_count() == 2 {
                    cx.emit(FileTreeEvent::Activated(id));
                }
            }))
            .into_any_element()
    }
}

/// The keyboard focus: a ring inside the selected row, drawn while the list has focus, so it
/// reads apart from the selected fill.
fn focus_ring(radius: Pixels, ring: Hsla) -> Div {
    div()
        .absolute()
        .inset_0()
        .border_1()
        .border_color(ring)
        .rounded(radius)
}

impl Render for FileTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        // In the list's place, not below its empty space.
        let body = if self.rows.is_empty() {
            div()
                .pt_4()
                .px_2()
                .text_sm()
                .text_center()
                .text_color(muted)
                .child(NO_MATCH)
                .into_any_element()
        } else {
            uniform_list(
                "file-tree-rows",
                self.rows.len(),
                cx.processor(|this, range: Range<usize>, window, cx| {
                    this.render_rows(range, window, cx)
                }),
            )
            .size_full()
            .track_scroll(&self.scroll)
            .into_any_element()
        };
        let list = div()
            .id("file-tree")
            .role(Role::Tree)
            .aria_label(LIST_LABEL)
            .relative()
            .flex_1()
            .min_h_0()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .child(body)
            .vertical_scrollbar(&self.scroll);
        v_flex()
            .size_full()
            .gap_2()
            .child(
                Input::new(&self.filter)
                    .small()
                    .cleanable(true)
                    .prefix(Icon::new(IconName::Search).small().text_color(muted))
                    .aria_label(FILTER_LABEL),
            )
            .child(list)
    }
}

#[cfg(test)]
mod tests {
    use super::{Movement, Node, expand_action, fallback_icon, navigate, visible_rows};
    use gpui_kit::accesskit::Action;
    use gpui_kit::component::IconName;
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
    #[test]
    fn folders_offer_the_opposite_of_their_state_unless_the_filter_holds_them_open() {
        assert_eq!(expand_action(true, false, false), Some(Action::Expand));
        assert_eq!(expand_action(true, true, false), Some(Action::Collapse));
        assert_eq!(expand_action(true, true, true), None);
        assert_eq!(expand_action(false, false, false), None);
        assert_eq!(expand_action(false, false, true), None);
    }
    #[test]
    fn nodes_without_an_icon_show_their_kind_and_a_folder_its_state() {
        assert!(matches!(fallback_icon(true, true), IconName::FolderOpen));
        assert!(matches!(fallback_icon(true, false), IconName::FolderClosed));
        assert!(matches!(fallback_icon(false, false), IconName::FileText));
        assert!(matches!(fallback_icon(false, true), IconName::FileText));
    }
}
