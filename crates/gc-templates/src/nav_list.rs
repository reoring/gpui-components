//! Navigation list: the sidebar of a window — sections of items with icons and badges, one item
//! active, an inline filter over item titles, collapsible sections, keyboard navigation, and a
//! compact icon-only form for a collapsed sidebar (a rail) with tooltips and monograms.
//!
//! [`NavList`] is plain data in, one event out: the owner gives [`NavSection`]s of [`NavItem`]s
//! with ids, icons and badges it chooses, and hears [`NavListEvent::ItemActivated`] with those ids
//! when the person opens an item. The activated item turns active at once; the owner can move the
//! active item itself with [`NavList::set_active`]. A section with an empty title is headless:
//! its items sit at the top level with no heading, which is how an entry that leads elsewhere (a
//! home page) reads as navigation rather than as a section.
//!
//! Which navigation to pick: this list is a view with state (filter, collapsed sections, keyboard
//! cursor) over a flat list of sections, drawn as a virtualized `uniform_list`, so it stays fast
//! for hundreds of items. The Kit's `Sidebar` is a stateless element with nested sub-menus, a
//! header and a footer and an animated icon-only mode, but no filter and no keyboard cursor: pick
//! it for a short, fixed menu. The `file-tree` template is for a hierarchy of any depth whose rows
//! are selected before they are opened (files, outlines).
//!
//! # Use
//!
//! ```ignore
//! let nav = cx.new(|cx| NavList::new(sections, NavOptions::default(), window, cx));
//! cx.subscribe(&nav, |this, _, event: &NavListEvent, cx| match event {
//!     NavListEvent::ItemActivated { section, item } => this.open(section, item, cx),
//! })
//! .detach();
//! // A collapsed sidebar shows the same list in its compact form:
//! nav.update(cx, |nav, cx| nav.set_compact(true, cx));
//! // Inside a parent with a definite height, e.g. a column of the `app-shell` template; its
//! // compact form fits that template's rail (`AppShell::set_rail`).
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up. Icons are `gpui_kit::assets::IconName`s; outside the Kit's default set they need
//! `gpui_kit::assets::AllAssets` or an `AssetSource` that adds them.
//!
//! # Adapt
//!
//! - The rows are a `uniform_list` of rows of one height, `ROW_HEIGHT` (`COMPACT_ROW_HEIGHT` in
//!   the compact form), so a list of any length draws only the rows in view. The Kit's `List`
//!   skips the heading of a section without items, which a collapsed section is, so it is not
//!   used here; one plain, testable projection ([`visible_rows`], [`navigate`]) owns the filter
//!   and the movement, as in the `file-tree` template.
//! - Type and geometry: titles are `ITEM_TEXT` rems, headings `HEADING_TEXT` (semibold, muted)
//!   and badges `BADGE_TEXT` with tabular figures, so counts keep their width as they change.
//!   Icons are `ICON_SIZE` in an `ICON_SLOT`. Rows are inset by the Kit's `px_2` and rounded by
//!   the theme's `radius`.
//! - Colours are the sidebar's: the active item takes the sidebar accent for its fill, its
//!   title, its icon and its badge, and a medium weight, all switched together with its
//!   accessible selected state. A row under the pointer gets a faint wash of the sidebar's text
//!   colour (`HOVER_OPACITY`), so hover never reads as selection. The keyboard cursor is a
//!   separate `ring` outline, drawn over either.
//! - Icons: an item without one keeps an empty icon slot when another item of the list has one,
//!   so titles stay aligned, and shows its [`monogram`] in the compact form. A list without any
//!   icon has no icon column.
//! - Badges are short texts at the end of a row (a count, `new`); they are also the row's
//!   accessible description, and in the compact form they go to the item's tooltip
//!   ([`compact_tooltip`]). A title too long for its row is cut at its end; the tooltip and the
//!   accessible name keep it whole.
//! - Filtering is a case-insensitive substring over item titles: only sections with matches
//!   remain, and they are shown open while the filter is set; clearing it restores the collapsed
//!   sections. The compact form has no filter and shows every section open, with a short rule
//!   between headed sections. `FILTER_PLACEHOLDER`, `NO_MATCH`.
//! - The filter field is the owner's choice: a list too short to need one hides it
//!   ([`NavOptions::hide_filter`], [`NavList::set_filter_hidden`]); a hidden filter filters
//!   nothing, and its text comes back with it.
//! - Accessibility: the list is a `tree` named `LIST_LABEL`. Headings are level-1 items with
//!   their expanded state that also answer an assistive technology's Expand and Collapse; items
//!   carry their level and selected state, and the cursor's row is reported as the focused node
//!   while the list has focus.
//!
//! # Keys
//!
//! Click an item to activate it; click a heading to collapse or expand its section. In the list:
//! Up and Down move the cursor without wrapping; Enter or Space activates the item or toggles the
//! heading under the cursor; Left collapses a section or moves to its heading; Right expands a
//! section or moves to its first item. The cursor is a ring drawn while the list has focus. In the
//! filter: Enter activates the cursor's item, or the first match; Escape clears the filter; Tab
//! moves to the list.

use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::{Arc, LazyLock};

use gpui_kit::accesskit::Action;
use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle,
    FontFeatures, FontWeight, Hsla, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement as _, Render, Role, ScrollStrategy, SharedString,
    StatefulInteractiveElement as _, Styled, Subscription, UniformListScrollHandle, Window, div,
    px, rems, uniform_list,
};

/// A row of the full form, as in a sidebar of notes or mailboxes.
const ROW_HEIGHT: f32 = 27.;
const COMPACT_ROW_HEIGHT: f32 = 36.;
/// The square an item's icon sits in, in the compact form.
const COMPACT_CELL: f32 = 30.;
const ICON_SLOT: f32 = 16.;
const ICON_SIZE: f32 = 15.;
/// Item titles, in rems: 13 px at the Kit's 16 px rem.
const ITEM_TEXT: f32 = 0.8125;
/// Section headings and badges, in rems: 11 px at the Kit's 16 px rem.
const HEADING_TEXT: f32 = 0.6875;
const BADGE_TEXT: f32 = 0.6875;
/// The rule between headed sections in the compact form.
const COMPACT_RULE: f32 = 16.;
/// How much of the sidebar's text colour washes a row under the pointer.
const HOVER_OPACITY: f32 = 0.06;
const FILTER_PLACEHOLDER: &str = "Filter";
const NO_MATCH: &str = "Nothing matches the filter";
const LIST_LABEL: &str = "Navigation";

/// Digits of one width (OpenType `tnum`), so a badge that counts keeps its width.
static TABULAR_FIGURES: LazyLock<FontFeatures> =
    LazyLock::new(|| FontFeatures(Arc::new(vec![("tnum".into(), 1)])));

/// One section of the list, e.g. Library. `id` is unique in the list. An empty `title` makes the
/// section headless: its items show at the top level and cannot be collapsed.
#[derive(Clone, Debug, PartialEq)]
pub struct NavSection {
    pub id: SharedString,
    pub title: SharedString,
    pub items: Vec<NavItem>,
}

/// One item of a section, e.g. Albums. `id` is unique in its section.
#[derive(Clone, Debug, PartialEq)]
pub struct NavItem {
    pub id: SharedString,
    pub title: SharedString,
    /// The item's icon; `None` keeps the icon slot empty (see `# Adapt`).
    pub icon: Option<IconName>,
    /// A short text at the end of the row, e.g. a count; `None` shows nothing.
    pub badge: Option<SharedString>,
}

/// The starting state of a list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NavOptions {
    /// The active item as `(section id, item id)`.
    pub active: Option<(SharedString, SharedString)>,
    /// Ids of the collapsed sections.
    pub collapsed: BTreeSet<SharedString>,
    /// The filter text.
    pub query: SharedString,
    /// Start in the compact form (see [`NavList::set_compact`]).
    pub compact: bool,
    /// Start without the filter field (see [`NavList::set_filter_hidden`]).
    pub hide_filter: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavListEvent {
    /// An item was clicked or entered; it is now the active item.
    ItemActivated {
        section: SharedString,
        item: SharedString,
    },
}

/// A row of the list, addressed by indices into the sections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavKey {
    Section(usize),
    Item(usize, usize),
}

/// A visible row: a heading, open or not, or an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NavRow {
    pub key: NavKey,
    /// For a heading: its items follow.
    pub open: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Movement {
    Next,
    Previous,
    /// From an item to its heading.
    Heading,
    /// From a heading to its first item.
    FirstItem,
}

pub struct NavList {
    sections: Vec<NavSection>,
    collapsed: BTreeSet<SharedString>,
    query: SharedString,
    active: Option<(usize, usize)>,
    cursor: Option<NavKey>,
    compact: bool,
    /// No filter field; the list filters nothing while it is hidden.
    hide_filter: bool,
    /// Whether any item has an icon; rebuilt with the sections, never per frame.
    icons: bool,
    /// The rows of the current state; rebuilt when it changes, never per frame.
    rows: Vec<NavRow>,
    filter: Entity<InputState>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    _filter_events: Subscription,
}

impl EventEmitter<NavListEvent> for NavList {}

impl NavList {
    pub fn new(
        sections: Vec<NavSection>,
        options: NavOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let filter = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(FILTER_PLACEHOLDER)
                .clean_on_escape()
                .default_value(options.query.clone())
        });
        let _filter_events = cx.subscribe(&filter, |this, input, event, cx| match event {
            InputEvent::Change => {
                this.query = input.read(cx).value();
                this.refresh(cx);
            }
            InputEvent::PressEnter { .. } => this.activate_from_filter(cx),
            InputEvent::Focus | InputEvent::Blur => {}
        });
        let active = options
            .active
            .as_ref()
            .and_then(|ids| find_item(&sections, ids));
        let mut list = Self {
            icons: any_icon(&sections),
            sections,
            collapsed: options.collapsed,
            query: options.query,
            active,
            cursor: active.map(|(s, i)| NavKey::Item(s, i)),
            compact: options.compact,
            hide_filter: options.hide_filter,
            rows: Vec::new(),
            filter,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            _filter_events,
        };
        list.rows = list.project();
        list
    }

    /// Replaces the sections; the active item is kept when it still exists.
    pub fn set_sections(&mut self, sections: Vec<NavSection>, cx: &mut Context<Self>) {
        let active = self.active_ids();
        self.icons = any_icon(&sections);
        self.sections = sections;
        self.active = active.and_then(|ids| find_item(&self.sections, &ids));
        self.cursor = self.active.map(|(s, i)| NavKey::Item(s, i));
        self.refresh(cx);
    }

    /// Marks an item active without emitting an event; `None` or an unknown id clears it.
    pub fn set_active(
        &mut self,
        active: Option<(SharedString, SharedString)>,
        cx: &mut Context<Self>,
    ) {
        self.active = active.and_then(|ids| find_item(&self.sections, &ids));
        cx.notify();
    }

    /// Draws the compact form (icons only, every section open, no filter) or the full one. The
    /// filter text and the collapsed sections are kept for the full form.
    pub fn set_compact(&mut self, compact: bool, cx: &mut Context<Self>) {
        if self.compact != compact {
            self.compact = compact;
            self.refresh(cx);
        }
    }

    /// Shows or hides the filter field. While it is hidden the list is not filtered; the text
    /// typed before is kept and filters again once the field shows.
    pub fn set_filter_hidden(&mut self, hidden: bool, cx: &mut Context<Self>) {
        if self.hide_filter != hidden {
            self.hide_filter = hidden;
            self.refresh(cx);
        }
    }

    fn active_ids(&self) -> Option<(SharedString, SharedString)> {
        let (s, i) = self.active?;
        let section = &self.sections[s];
        Some((section.id.clone(), section.items[i].id.clone()))
    }

    /// The rows of the current state: [`visible_rows`], or in the compact form every item.
    fn project(&self) -> Vec<NavRow> {
        if self.compact {
            let mut rows = visible_rows(&self.sections, &BTreeSet::new(), "");
            rows.retain(|row| matches!(row.key, NavKey::Item(..)));
            rows
        } else {
            let query = if self.hide_filter { "" } else { &self.query };
            visible_rows(&self.sections, &self.collapsed, query)
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.rows = self.project();
        cx.notify();
    }

    fn filtering(&self) -> bool {
        !self.compact && !self.hide_filter && !self.query.trim().is_empty()
    }

    fn move_cursor(&mut self, key: NavKey, cx: &mut Context<Self>) {
        self.cursor = Some(key);
        if let Some(ix) = self.rows.iter().position(|row| row.key == key) {
            self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    fn activate(&mut self, s: usize, i: usize, cx: &mut Context<Self>) {
        self.active = Some((s, i));
        self.move_cursor(NavKey::Item(s, i), cx);
        let section = &self.sections[s];
        cx.emit(NavListEvent::ItemActivated {
            section: section.id.clone(),
            item: section.items[i].id.clone(),
        });
    }

    fn toggle(&mut self, s: usize, cx: &mut Context<Self>) {
        if self.filtering() || self.compact {
            return;
        }
        let id = self.sections[s].id.clone();
        if !self.collapsed.remove(&id) {
            self.collapsed.insert(id);
        }
        self.cursor = Some(NavKey::Section(s));
        self.refresh(cx);
    }

    /// Enter in the filter: the cursor's item when it is visible, else the first match.
    fn activate_from_filter(&mut self, cx: &mut Context<Self>) {
        let visible = |key: &NavKey| self.rows.iter().any(|row| row.key == *key);
        let target = self
            .cursor
            .filter(|key| matches!(key, NavKey::Item(..)) && visible(key))
            .or_else(|| {
                self.rows
                    .iter()
                    .map(|row| row.key)
                    .find(|key| matches!(key, NavKey::Item(..)))
            });
        if let Some(NavKey::Item(s, i)) = target {
            self.activate(s, i, cx);
        }
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let current = self
            .rows
            .iter()
            .copied()
            .find(|row| Some(row.key) == self.cursor);
        let movement = match (event.keystroke.key.as_str(), current) {
            ("up", _) => Movement::Previous,
            ("down", _) => Movement::Next,
            ("enter" | "space", Some(row)) => {
                match row.key {
                    NavKey::Item(s, i) => self.activate(s, i, cx),
                    NavKey::Section(s) => self.toggle(s, cx),
                }
                cx.stop_propagation();
                return;
            }
            (
                "left",
                Some(NavRow {
                    key: NavKey::Section(s),
                    open: true,
                }),
            )
            | (
                "right",
                Some(NavRow {
                    key: NavKey::Section(s),
                    open: false,
                }),
            ) => {
                self.toggle(s, cx);
                cx.stop_propagation();
                return;
            }
            ("left", _) => Movement::Heading,
            ("right", _) => Movement::FirstItem,
            _ => return,
        };
        if let Some(key) = navigate(&self.rows, self.cursor, movement) {
            self.move_cursor(key, cx);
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
            .filter_map(|ix| self.rows.get(ix).map(|row| (ix, *row)))
            .map(|(ix, row)| {
                let cursor = focused && Some(row.key) == self.cursor;
                match row.key {
                    NavKey::Section(s) => self.render_heading(ix, s, row.open, cursor, cx),
                    NavKey::Item(s, i) if self.compact => {
                        self.render_compact_item(ix, (s, i), cursor, cx)
                    }
                    NavKey::Item(s, i) => self.render_item(ix, (s, i), cursor, cx),
                }
            })
            .collect()
    }

    fn render_heading(
        &self,
        ix: usize,
        s: usize,
        open: bool,
        cursor: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let section = &self.sections[s];
        let theme = cx.theme();
        let (radius, muted, hover) = (
            theme.radius,
            theme.muted_foreground,
            theme.sidebar_foreground,
        );
        let filtering = self.filtering();
        let chevron = if open {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let list = cx.entity().downgrade();
        h_flex()
            .id(("nav-row", ix))
            .role(Role::TreeItem)
            .accessibility_id(SharedString::from(format!("nav.section.{}", section.id)))
            .aria_label(section.title.clone())
            .aria_level(1)
            .aria_expanded(open)
            .when(cursor, |el| el.aria_active_descendant())
            .relative()
            .w_full()
            .h(px(ROW_HEIGHT))
            .flex_shrink_0()
            // The title sits low in its row: the room above it separates the sections.
            .items_end()
            .pb_1()
            .px_2()
            .gap_1()
            .rounded(radius)
            .text_size(rems(HEADING_TEXT))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(muted)
            .when(!filtering, |el| {
                el.cursor_pointer()
                    .hover(move |el| el.text_color(hover))
                    .on_a11y_action(
                        if open {
                            Action::Collapse
                        } else {
                            Action::Expand
                        },
                        move |_, _, cx| {
                            list.update(cx, |this, cx| this.toggle(s, cx)).ok();
                        },
                    )
            })
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(section.title.clone()),
                    )
                    .when(!filtering, |el| el.child(Icon::new(chevron).xsmall())),
            )
            .when(cursor, |el| el.child(cursor_ring(cx)))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                window.focus(&this.focus, cx);
                this.toggle(s, cx);
            }))
            .into_any_element()
    }

    fn render_item(
        &self,
        ix: usize,
        (s, i): (usize, usize),
        cursor: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let section = &self.sections[s];
        let item = &section.items[i];
        let active = self.active == Some((s, i));
        let colors = RowColors::new(active, cx);
        let headless = section.title.is_empty();
        let tooltip = compact_tooltip(item);
        h_flex()
            .id(("nav-row", ix))
            .role(Role::TreeItem)
            .accessibility_id(item_accessibility_id(section, item))
            .aria_label(item.title.clone())
            .when_some(item.badge.clone(), |row, badge| row.aria_description(badge))
            .aria_level(if headless { 1 } else { 2 })
            .aria_selected(active)
            .when(cursor, |row| row.aria_active_descendant())
            .relative()
            .w_full()
            .h(px(ROW_HEIGHT))
            .flex_shrink_0()
            .px_2()
            .gap_2()
            .rounded(cx.theme().radius)
            .text_size(rems(ITEM_TEXT))
            .cursor_pointer()
            .map(|row| colors.paint(row, active))
            .when(self.icons, |row| {
                row.child(
                    h_flex()
                        .w(px(ICON_SLOT))
                        .flex_shrink_0()
                        .justify_center()
                        .children(item.icon.map(|icon| {
                            Icon::new(icon)
                                .with_size(px(ICON_SIZE))
                                .text_color(colors.icon)
                        })),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(item.title.clone()),
            )
            .children(item.badge.clone().map(|badge| {
                div()
                    .flex_shrink_0()
                    .text_size(rems(BADGE_TEXT))
                    .font_features(TABULAR_FIGURES.clone())
                    .text_color(colors.icon)
                    .child(badge)
            }))
            .when(cursor, |row| row.child(cursor_ring(cx)))
            .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                window.focus(&this.focus, cx);
                this.activate(s, i, cx);
            }))
            .into_any_element()
    }

    fn render_compact_item(
        &self,
        ix: usize,
        (s, i): (usize, usize),
        cursor: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let section = &self.sections[s];
        let item = &section.items[i];
        let active = self.active == Some((s, i));
        let colors = RowColors::new(active, cx);
        let theme = cx.theme();
        let rule = (i == 0 && ix > 0 && !section.title.is_empty()).then(|| {
            h_flex()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .justify_center()
                .child(div().w(px(COMPACT_RULE)).h(px(1.)).bg(theme.sidebar_border))
        });
        let mark = match item.icon {
            Some(icon) => Icon::new(icon)
                .with_size(px(ICON_SIZE))
                .text_color(colors.icon)
                .into_any_element(),
            None => div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors.icon)
                .child(monogram(&item.title))
                .into_any_element(),
        };
        let cell = h_flex()
            .relative()
            .size(px(COMPACT_CELL))
            .justify_center()
            .rounded(theme.radius)
            .map(|cell| colors.paint(cell, active))
            .child(mark)
            .when(cursor, |cell| cell.child(cursor_ring(cx)));
        let tooltip = compact_tooltip(item);
        div()
            .id(("nav-row", ix))
            .role(Role::TreeItem)
            .accessibility_id(item_accessibility_id(section, item))
            .aria_label(item.title.clone())
            .when_some(item.badge.clone(), |row, badge| row.aria_description(badge))
            .aria_selected(active)
            .when(cursor, |row| row.aria_active_descendant())
            .relative()
            .w_full()
            .h(px(COMPACT_ROW_HEIGHT))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .children(rule)
            .child(cell)
            .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                window.focus(&this.focus, cx);
                this.activate(s, i, cx);
            }))
            .into_any_element()
    }
}

fn item_accessibility_id(section: &NavSection, item: &NavItem) -> SharedString {
    format!("nav.item.{}.{}", section.id, item.id).into()
}

/// The colours of an item row: the sidebar's, or its accent's for the active item.
struct RowColors {
    fill: Hsla,
    hover: Hsla,
    text: Hsla,
    /// Icons and badges: quieter than the title unless the row is active.
    icon: Hsla,
}

impl RowColors {
    fn new(active: bool, cx: &App) -> Self {
        let theme = cx.theme();
        Self {
            fill: theme.sidebar_accent,
            // A wash of the text colour rather than of the accent: hover is not selection.
            hover: theme.sidebar_foreground.opacity(HOVER_OPACITY),
            text: if active {
                theme.sidebar_accent_foreground
            } else {
                theme.sidebar_foreground
            },
            icon: if active {
                theme.sidebar_accent_foreground
            } else {
                theme.muted_foreground
            },
        }
    }

    /// The active row is filled and heavier; the others are washed lightly under the pointer.
    fn paint<E: Styled + InteractiveElement>(&self, row: E, active: bool) -> E {
        let row = row.text_color(self.text);
        if active {
            row.bg(self.fill).font_weight(FontWeight::MEDIUM)
        } else {
            let hover = self.hover;
            row.hover(move |row| row.bg(hover))
        }
    }
}

/// The keyboard cursor: a ring inside the row, drawn while the list has focus.
fn cursor_ring(cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .absolute()
        .inset_0()
        .border_1()
        .border_color(theme.ring)
        .rounded(theme.radius)
}

impl Render for NavList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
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
                "nav-rows",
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
            .id("nav-list")
            .role(Role::Tree)
            .aria_label(LIST_LABEL)
            .relative()
            .flex_1()
            .min_h_0()
            .track_focus(&self.focus)
            .tab_index(0)
            .on_key_down(cx.listener(Self::key))
            .child(body)
            .vertical_scrollbar(&self.scroll);
        v_flex()
            .size_full()
            .gap_2()
            .map(|column| {
                if self.compact {
                    column.py_2().px_1()
                } else {
                    column.p_2()
                }
            })
            .when(!self.compact && !self.hide_filter, |column| {
                column.child(
                    Input::new(&self.filter)
                        .small()
                        .cleanable(true)
                        .prefix(Icon::new(IconName::Search).small().text_color(muted))
                        .aria_label(FILTER_PLACEHOLDER),
                )
            })
            .child(list)
    }
}

/// The rows to draw, in order. A non-empty `query` keeps the items whose title contains it
/// (case-insensitive) and the sections that have such items, shown open; otherwise every section
/// is listed and the items of the sections in `collapsed` are left out. A headless section (empty
/// title) has no heading row and is always open.
pub fn visible_rows(
    sections: &[NavSection],
    collapsed: &BTreeSet<SharedString>,
    query: &str,
) -> Vec<NavRow> {
    let query = query.trim().to_lowercase();
    let mut rows = Vec::new();
    for (s, section) in sections.iter().enumerate() {
        let items: Vec<usize> = (0..section.items.len())
            .filter(|&i| query.is_empty() || section.items[i].title.to_lowercase().contains(&query))
            .collect();
        if !query.is_empty() && items.is_empty() {
            continue;
        }
        let headless = section.title.is_empty();
        let open = headless || !query.is_empty() || !collapsed.contains(&section.id);
        if !headless {
            rows.push(NavRow {
                key: NavKey::Section(s),
                open,
            });
        }
        if open {
            rows.extend(items.into_iter().map(|i| NavRow {
                key: NavKey::Item(s, i),
                open: false,
            }));
        }
    }
    rows
}

/// Where the cursor goes. No wrap; a cursor that is not visible moves to the first row, or to the
/// last one for [`Movement::Previous`]. [`Movement::Heading`] stays on an item without a visible
/// heading.
pub fn navigate(rows: &[NavRow], cursor: Option<NavKey>, movement: Movement) -> Option<NavKey> {
    let Some(ix) = rows.iter().position(|row| Some(row.key) == cursor) else {
        return match movement {
            Movement::Previous => rows.last(),
            _ => rows.first(),
        }
        .map(|row| row.key);
    };
    let row = rows[ix];
    let target = match (movement, row.key) {
        (Movement::Next, _) => rows.get(ix + 1).unwrap_or(&row).key,
        (Movement::Previous, _) => rows[ix.saturating_sub(1)].key,
        (Movement::Heading, NavKey::Item(s, _))
            if rows.iter().any(|other| other.key == NavKey::Section(s)) =>
        {
            NavKey::Section(s)
        }
        (Movement::FirstItem, NavKey::Section(s)) => {
            rows.get(ix + 1)
                .filter(|next| matches!(next.key, NavKey::Item(owner, _) if owner == s))
                .unwrap_or(&row)
                .key
        }
        (Movement::Heading | Movement::FirstItem, key) => key,
    };
    Some(target)
}

/// What the compact form shows for an item without an icon: the first letter or digit of its
/// title, upper-cased; `·` for a title without one.
pub fn monogram(title: &str) -> SharedString {
    title.chars().find(|c| c.is_alphanumeric()).map_or_else(
        || "·".into(),
        |c| c.to_uppercase().collect::<String>().into(),
    )
}

/// The tooltip of an item in the compact form: its title, and its badge when it has one.
pub fn compact_tooltip(item: &NavItem) -> SharedString {
    match &item.badge {
        Some(badge) => format!("{} · {badge}", item.title).into(),
        None => item.title.clone(),
    }
}

/// The indices of the item `(section id, item id)` names, if it exists.
fn find_item(
    sections: &[NavSection],
    ids: &(SharedString, SharedString),
) -> Option<(usize, usize)> {
    let s = sections.iter().position(|section| section.id == ids.0)?;
    let i = sections[s].items.iter().position(|item| item.id == ids.1)?;
    Some((s, i))
}

/// Whether any item of `sections` has an icon.
fn any_icon(sections: &[NavSection]) -> bool {
    sections
        .iter()
        .any(|section| section.items.iter().any(|item| item.icon.is_some()))
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the glob would bring in GPUI's `test` attribute in place of the built-in one.
    use super::{
        Movement, NavItem, NavKey, NavRow, NavSection, any_icon, compact_tooltip, find_item,
        monogram, navigate, visible_rows,
    };
    use gpui_kit::SharedString;
    use gpui_kit::assets::IconName;
    use std::collections::BTreeSet;

    fn section(id: &str, items: &[&str]) -> NavSection {
        NavSection {
            id: SharedString::from(id.to_owned()),
            title: SharedString::from(id.to_owned()),
            items: items
                .iter()
                .map(|title| NavItem {
                    id: SharedString::from(title.to_lowercase()),
                    title: SharedString::from((*title).to_owned()),
                    icon: None,
                    badge: None,
                })
                .collect(),
        }
    }

    fn sections() -> Vec<NavSection> {
        vec![
            section("Library", &["Albums", "Artists", "Songs"]),
            section("Playlists", &["Focus", "Road trip"]),
            section("Devices", &["Living room"]),
        ]
    }

    fn keys(rows: &[NavRow]) -> Vec<NavKey> {
        rows.iter().map(|row| row.key).collect()
    }

    fn collapsed(id: &str) -> BTreeSet<SharedString> {
        BTreeSet::from([SharedString::from(id.to_owned())])
    }

    #[test]
    fn collapsed_sections_keep_their_heading_only() {
        let rows = visible_rows(&sections(), &collapsed("Playlists"), "");
        assert_eq!(
            keys(&rows),
            [
                NavKey::Section(0),
                NavKey::Item(0, 0),
                NavKey::Item(0, 1),
                NavKey::Item(0, 2),
                NavKey::Section(1),
                NavKey::Section(2),
                NavKey::Item(2, 0),
            ]
        );
        assert!(rows[0].open && !rows[4].open);
    }

    #[test]
    fn the_filter_keeps_matching_items_in_open_sections() {
        let sections = sections();
        let collapsed = collapsed("Playlists");
        let rows = visible_rows(&sections, &collapsed, "  RO ");
        assert_eq!(
            keys(&rows),
            [
                NavKey::Section(1),
                NavKey::Item(1, 1),
                NavKey::Section(2),
                NavKey::Item(2, 0),
            ]
        );
        assert!(rows[0].open, "a collapsed section opens while filtering");
        assert!(visible_rows(&sections, &collapsed, "absent").is_empty());
        assert_eq!(visible_rows(&sections, &collapsed, "").len(), 7);
    }

    #[test]
    fn the_filter_matches_item_titles_not_section_titles() {
        assert!(visible_rows(&sections(), &BTreeSet::new(), "library").is_empty());
    }

    #[test]
    fn the_cursor_moves_over_visible_rows_without_wrapping() {
        let rows = visible_rows(&sections(), &BTreeSet::new(), "");
        for (cursor, movement, expected) in [
            (None, Movement::Next, NavKey::Section(0)),
            (None, Movement::Previous, NavKey::Item(2, 0)),
            (Some(NavKey::Item(0, 2)), Movement::Next, NavKey::Section(1)),
            (
                Some(NavKey::Section(1)),
                Movement::Previous,
                NavKey::Item(0, 2),
            ),
            (Some(NavKey::Item(2, 0)), Movement::Next, NavKey::Item(2, 0)),
            (
                Some(NavKey::Section(0)),
                Movement::Previous,
                NavKey::Section(0),
            ),
            (
                Some(NavKey::Item(1, 1)),
                Movement::Heading,
                NavKey::Section(1),
            ),
            (
                Some(NavKey::Section(1)),
                Movement::FirstItem,
                NavKey::Item(1, 0),
            ),
            (
                Some(NavKey::Section(1)),
                Movement::Heading,
                NavKey::Section(1),
            ),
            (
                Some(NavKey::Item(0, 0)),
                Movement::FirstItem,
                NavKey::Item(0, 0),
            ),
        ] {
            assert_eq!(navigate(&rows, cursor, movement), Some(expected));
        }
        assert_eq!(navigate(&[], None, Movement::Next), None);
    }

    #[test]
    fn first_item_stays_on_a_collapsed_heading() {
        let rows = visible_rows(&sections(), &collapsed("Library"), "");
        assert_eq!(
            navigate(&rows, Some(NavKey::Section(0)), Movement::FirstItem),
            Some(NavKey::Section(0))
        );
    }

    #[test]
    fn items_are_found_by_owner_ids() {
        let sections = sections();
        let ids = |s: &str, i: &str| {
            (
                SharedString::from(s.to_owned()),
                SharedString::from(i.to_owned()),
            )
        };
        assert_eq!(
            find_item(&sections, &ids("Playlists", "road trip")),
            Some((1, 1))
        );
        assert_eq!(find_item(&sections, &ids("Playlists", "albums")), None);
        assert_eq!(find_item(&sections, &ids("Other", "albums")), None);
    }

    /// The sections behind a headless one, as a sidebar with a way home has them.
    fn with_home() -> Vec<NavSection> {
        let mut home = section("home", &["Home"]);
        home.title = SharedString::default();
        let mut all = vec![home];
        all.extend(sections());
        all
    }

    #[test]
    fn a_headless_section_has_no_heading_and_never_collapses() {
        let collapsed = collapsed("home");
        let rows = visible_rows(&with_home(), &collapsed, "");
        assert_eq!(
            keys(&rows[..3]),
            [NavKey::Item(0, 0), NavKey::Section(1), NavKey::Item(1, 0)]
        );
        let filtered = visible_rows(&with_home(), &collapsed, "hom");
        assert_eq!(keys(&filtered), [NavKey::Item(0, 0)]);
        assert!(
            visible_rows(&with_home(), &collapsed, "albums")
                .iter()
                .all(|row| row.key != NavKey::Item(0, 0))
        );
    }

    #[test]
    fn heading_stays_on_an_item_without_a_visible_heading() {
        let rows = visible_rows(&with_home(), &BTreeSet::new(), "");
        assert_eq!(
            navigate(&rows, Some(NavKey::Item(0, 0)), Movement::Heading),
            Some(NavKey::Item(0, 0))
        );
        assert_eq!(
            navigate(&rows, Some(NavKey::Item(0, 0)), Movement::Next),
            Some(NavKey::Section(1))
        );
    }

    #[test]
    fn the_monogram_is_the_first_letter_or_digit_upper_cased() {
        assert_eq!(monogram("albums").as_ref(), "A");
        assert_eq!(monogram("  _3d prints").as_ref(), "3");
        assert_eq!(monogram("ßeta").as_ref(), "SS");
        assert_eq!(monogram("--").as_ref(), "·");
    }

    #[test]
    fn the_compact_tooltip_adds_the_badge() {
        let mut item = sections()[0].items[0].clone();
        assert_eq!(compact_tooltip(&item).as_ref(), "Albums");
        item.badge = Some("1.2k".into());
        assert_eq!(compact_tooltip(&item).as_ref(), "Albums · 1.2k");
    }

    #[test]
    fn one_icon_is_enough_for_an_icon_column() {
        let mut all = sections();
        assert!(!any_icon(&all));
        all[2].items[0].icon = Some(IconName::Speaker);
        assert!(any_icon(&all));
    }
}
