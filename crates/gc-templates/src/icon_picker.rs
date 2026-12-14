//! Icon picker: a search field over a scrolling grid of icons, with a row of recently chosen icons
//! and the current icon marked; it reports the name of the icon chosen. The grid is a list box
//! the keyboard walks as well as the pointer: a ring marks the cell the keys are on, a fill marks
//! the current icon, so the two never read as one.
//!
//! A block, not an overlay: how a picker opens differs by application (a dialog, a popover under
//! an icon button, a settings row), so the picker is a view to place in any of them. The icons are
//! plain data — a name, a Lucide `IconName` and search keywords — and searching is the free
//! function [`search_icons`]. The grid is virtualised, so the whole Lucide set stays smooth. It is
//! as tall as its rows up to `MAX_GRID_HEIGHT`, then scrolls: the search field stays where it is
//! and only the bottom edge moves as the query narrows, so a popover or a settings row holding
//! the picker never shows a mostly empty card for a narrow query.
//!
//! # Use
//!
//! ```ignore
//! let picker = cx.new(|cx| IconPicker::new(icons, current_name, recent_names, window, cx));
//! cx.subscribe(&picker, |this, picker, event: &IconPickerEvent, cx| {
//!     let IconPickerEvent::Chosen(name) = event;
//!     this.set_icon(name.clone(), cx);
//!     this.recent_icons = picker.read(cx).recent().to_vec(); // persist if wanted
//! })
//! .detach();
//! // In a dialog body, a popover or a page; give it a width of about `COLUMNS * CELL` + 24 px:
//! let dialog_picker = picker.clone();
//! window.open_dialog(cx, move |dialog, _, _| dialog.title("Icon").child(dialog_picker.clone()));
//! picker.update(cx, |picker, cx| picker.focus(window, cx));
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up. Icons outside the Kit's default set need the application's asset source (or
//! `gpui_kit::assets::AllAssets`).
//!
//! # Adapt
//!
//! - [`IconChoice`]: one per icon offered; build them from `IconName::ALL` for the whole set.
//! - `COLUMNS`, `CELL`, `MAX_GRID_HEIGHT`: the grid geometry; `RECENT_LIMIT`: how many recent icons
//!   are kept (one row).
//! - `PLACEHOLDER`, `SEARCH_LABEL`, `GRID_LABEL`, `RECENT`, `ALL_ICONS`, `MATCHES`, the empty
//!   text: the wording.
//! - To close a dialog or popover on a choice, close it in the `Chosen` handler; to clear the
//!   icon, give the host a Remove button beside the picker.
//!
//! # Keys
//!
//! - Typing filters the grid and puts the keys on its first cell; Enter chooses that cell while a
//!   query is typed (in the browser the GPUI web platform delivers Enter twice, which chooses the
//!   same icon twice). While an input method composes, nothing is filtered: the grid follows the
//!   query when the composition is committed, and Enter belongs to the input method until then.
//! - Down in the search field moves the focus into the grid, onto the cell the keys are on.
//! - In the grid: the arrow keys move between cells (Left and Right run on across rows, Up and
//!   Down keep the column), Home and End go to the first and the last cell, Enter or Space
//!   chooses. Up from the first row, or Escape, gives the focus back to the search field; a host
//!   that binds Escape itself (a dialog) closes instead.
//! - The grid is one tab stop. A screen reader hears each cell's icon name and whether it is the
//!   current icon, and follows the cell the keys are on.

use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::base::actions::Confirm;
use gpui_kit::component::input::{Input, InputEvent, InputState, MoveDown};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable as _,
    FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render,
    Role, ScrollStrategy, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    UniformListScrollHandle, Window, div, px, uniform_list,
};

/// Cells per grid row.
const COLUMNS: usize = 10;
/// Side of a cell, and height of a section header.
const CELL: f32 = 34.;
/// Tallest the grid grows before it scrolls: seven rows, the default sections of a short list.
const MAX_GRID_HEIGHT: f32 = 7. * CELL;
/// Recent icons kept: one grid row.
const RECENT_LIMIT: usize = COLUMNS;
const PLACEHOLDER: &str = "Search icons";
/// The search field's accessible name, which stays when a query hides the placeholder.
const SEARCH_LABEL: &str = "Search icons";
/// The grid's accessible name.
const GRID_LABEL: &str = "Icons";
const RECENT: &str = "Recent";
const ALL_ICONS: &str = "Icons";
const MATCHES: &str = "Matches";

/// One icon the picker offers.
#[derive(Clone, Debug, PartialEq)]
pub struct IconChoice {
    /// What [`IconPickerEvent::Chosen`] reports and the tooltip shows, e.g. `book-open`.
    pub name: SharedString,
    pub icon: IconName,
    /// More words a search finds it by, e.g. `read`, `manual` for `book-open`.
    pub keywords: Vec<SharedString>,
}

pub enum IconPickerEvent {
    /// A cell was clicked, or chosen with Enter or Space: the icon's name.
    Chosen(SharedString),
}

/// One row of the grid: a section header or up to [`COLUMNS`] cells (indices into the icons).
#[derive(Clone, Debug, PartialEq, Eq)]
enum GridRow {
    Header(SharedString),
    Cells(Vec<usize>),
}

/// A cell of the grid: its row among the grid's rows, and its column.
type GridCell = (usize, usize);

/// Where a key moves the keyboard's cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Left,
    Right,
    Up,
    Down,
    First,
    Last,
}

pub struct IconPicker {
    icons: Vec<IconChoice>,
    selected: Option<SharedString>,
    recent: Vec<SharedString>,
    query: Entity<InputState>,
    rows: Vec<GridRow>,
    /// The cell the keys are on; `None` only while nothing matches.
    active: Option<GridCell>,
    /// The grid's focus: one tab stop for all its cells.
    grid_focus: FocusHandle,
    scroll: UniformListScrollHandle,
    _query_events: Subscription,
}

impl EventEmitter<IconPickerEvent> for IconPicker {}

impl IconPicker {
    /// `selected`: the name of the icon set now; `recent`: names of recently chosen icons, newest
    /// first (names not among `icons` are skipped).
    pub fn new(
        icons: Vec<IconChoice>,
        selected: Option<SharedString>,
        recent: Vec<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(PLACEHOLDER));
        let _query_events = cx.subscribe(&query, |this, _, event: &InputEvent, cx| match event {
            InputEvent::Change => {
                // A new query puts the keys on the first match.
                this.active = None;
                this.rebuild(cx);
                this.scroll.scroll_to_item(0, ScrollStrategy::Top);
            }
            InputEvent::PressEnter { .. } => {
                if !this.query.read(cx).value().trim().is_empty() {
                    this.choose_active(cx);
                }
            }
            InputEvent::Focus | InputEvent::Blur => {}
        });
        let mut picker = Self {
            icons,
            selected,
            recent,
            query,
            rows: Vec::new(),
            active: None,
            grid_focus: cx.focus_handle().tab_stop(true),
            scroll: UniformListScrollHandle::new(),
            _query_events,
        };
        picker.rebuild(cx);
        picker
    }

    /// The recent icons now, newest first, for the application to keep.
    pub fn recent(&self) -> &[SharedString] {
        &self.recent
    }

    /// Put `query` in the search field and filter by it.
    pub fn set_query(
        &mut self,
        query: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let query = query.into();
        self.query
            .update(cx, |input, cx| input.set_value(query, window, cx));
        self.active = None;
        self.rebuild(cx);
    }

    /// Focus the search field.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.query.update(cx, |input, cx| input.focus(window, cx));
    }

    /// Recompute the rows. The keys stay on the icon they were on, at its place nearest the
    /// row they were on (a choice can add it to the Recent row too); else they go to the first
    /// cell.
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let held = (self.active).and_then(|at| icon_at(&self.rows, at).map(|ix| (ix, at.0)));
        let query = self.query.read(cx).value();
        let sections = if query.trim().is_empty() {
            let recent = (self.recent.iter())
                .filter_map(|name| self.icons.iter().position(|icon| &icon.name == name))
                .collect();
            vec![
                (Some(RECENT.into()), recent),
                (Some(ALL_ICONS.into()), (0..self.icons.len()).collect()),
            ]
        } else {
            vec![(Some(MATCHES.into()), search_icons(&self.icons, &query))]
        };
        self.rows = grid_rows(sections, COLUMNS);
        self.active = held
            .and_then(|(ix, row)| locate(&self.rows, ix, row))
            .or_else(|| first_cell(&self.rows));
        cx.notify();
    }

    fn choose(&mut self, ix: usize, cx: &mut Context<Self>) {
        let name = self.icons[ix].name.clone();
        self.selected = Some(name.clone());
        remember(&mut self.recent, &name, RECENT_LIMIT);
        self.rebuild(cx);
        cx.emit(IconPickerEvent::Chosen(name));
    }

    /// Choose the icon the keys are on.
    fn choose_active(&mut self, cx: &mut Context<Self>) {
        if let Some(ix) = self.active.and_then(|at| icon_at(&self.rows, at)) {
            self.choose(ix, cx);
        }
    }

    /// Move the focus from the search field to the grid, onto the cell the keys are on.
    fn enter_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((row, _)) = self.active {
            self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
        window.focus(&self.grid_focus, cx);
        cx.notify();
    }

    /// Give the focus back to the search field, with the grid scrolled to its top.
    fn leave_grid(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.focus(window, cx);
        cx.notify();
    }

    fn step(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.active else {
            return;
        };
        match move_cursor(&self.rows, at, step) {
            Some(next) => {
                self.active = Some(next);
                // A section's header comes into view with its first row.
                let row = match next.0.checked_sub(1).map(|above| &self.rows[above]) {
                    Some(GridRow::Header(_)) => next.0 - 1,
                    _ => next.0,
                };
                self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
                cx.notify();
            }
            None => self.leave_grid(window, cx),
        }
    }

    fn on_grid_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let step = match event.keystroke.key.as_str() {
            "left" => Step::Left,
            "right" => Step::Right,
            "up" => Step::Up,
            "down" => Step::Down,
            "home" => Step::First,
            "end" => Step::Last,
            "enter" | "space" => {
                cx.stop_propagation();
                self.choose_active(cx);
                return;
            }
            "escape" => {
                cx.stop_propagation();
                self.leave_grid(window, cx);
                return;
            }
            _ => return,
        };
        cx.stop_propagation();
        self.step(step, window, cx);
    }
}

/// The icons matching every word of `query` (split on whitespace, `-` and `_`, ignoring case),
/// as indices into `icons`: first those whose name has every word, then those that need their
/// keywords, each in the order of `icons`. An empty query matches nothing.
pub fn search_icons(icons: &[IconChoice], query: &str) -> Vec<usize> {
    let words: Vec<String> = query
        .split(|c: char| c.is_whitespace() || matches!(c, '-' | '_'))
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    if words.is_empty() {
        return Vec::new();
    }
    let (mut by_name, mut by_keyword) = (Vec::new(), Vec::new());
    for (ix, icon) in icons.iter().enumerate() {
        let name = icon.name.to_lowercase();
        let keywords: Vec<String> = icon.keywords.iter().map(|k| k.to_lowercase()).collect();
        if words.iter().all(|word| name.contains(word.as_str())) {
            by_name.push(ix);
        } else if words.iter().all(|word| {
            name.contains(word.as_str()) || keywords.iter().any(|k| k.contains(word.as_str()))
        }) {
            by_keyword.push(ix);
        }
    }
    by_name.extend(by_keyword);
    by_name
}

/// The rows of `sections` (an optional header, then the cells, `columns` per row); empty sections
/// are left out, header included.
fn grid_rows(sections: Vec<(Option<SharedString>, Vec<usize>)>, columns: usize) -> Vec<GridRow> {
    let mut rows = Vec::new();
    for (header, cells) in sections {
        if cells.is_empty() {
            continue;
        }
        rows.extend(header.map(GridRow::Header));
        rows.extend(
            cells
                .chunks(columns)
                .map(|chunk| GridRow::Cells(chunk.to_vec())),
        );
    }
    rows
}

/// How many cells `rows[row]` has; `None` for a header or past the end.
fn cells_in(rows: &[GridRow], row: usize) -> Option<usize> {
    match rows.get(row) {
        Some(GridRow::Cells(cells)) if !cells.is_empty() => Some(cells.len()),
        _ => None,
    }
}

/// The icon in cell `at`, if `at` is a cell.
fn icon_at(rows: &[GridRow], (row, column): GridCell) -> Option<usize> {
    match rows.get(row)? {
        GridRow::Cells(cells) => cells.get(column).copied(),
        GridRow::Header(_) => None,
    }
}

fn first_cell(rows: &[GridRow]) -> Option<GridCell> {
    (0..rows.len()).find_map(|row| cells_in(rows, row).map(|_| (row, 0)))
}

fn last_cell(rows: &[GridRow]) -> Option<GridCell> {
    (0..rows.len())
        .rev()
        .find_map(|row| cells_in(rows, row).map(|cells| (row, cells - 1)))
}

/// The cell holding icon `ix` nearest to row `near`: an icon can be in the Recent row and in the
/// full list.
fn locate(rows: &[GridRow], ix: usize, near: usize) -> Option<GridCell> {
    rows.iter()
        .enumerate()
        .filter_map(|(row, cells)| match cells {
            GridRow::Cells(cells) => cells.iter().position(|&i| i == ix).map(|c| (row, c)),
            GridRow::Header(_) => None,
        })
        .min_by_key(|&(row, _)| row.abs_diff(near))
}

/// Where `step` takes the keys from cell `at`. Headers are skipped; Left and Right run on across
/// rows and stop at the ends; Up and Down keep the column, or take the last cell of a shorter
/// row, and Down stops at the last row. `None`: Up from the first row, where the search field is
/// next.
fn move_cursor(rows: &[GridRow], at: GridCell, step: Step) -> Option<GridCell> {
    let (row, column) = at;
    let previous = (0..row)
        .rev()
        .find_map(|r| cells_in(rows, r).map(|cells| (r, cells)));
    let next = (row + 1..rows.len()).find_map(|r| cells_in(rows, r).map(|cells| (r, cells)));
    let cells = cells_in(rows, row).unwrap_or(column + 1);
    Some(match step {
        Step::Left if column > 0 => (row, column - 1),
        Step::Left => previous.map_or(at, |(r, cells)| (r, cells - 1)),
        Step::Right if column + 1 < cells => (row, column + 1),
        Step::Right => next.map_or(at, |(r, _)| (r, 0)),
        Step::Up => {
            let (r, cells) = previous?;
            (r, column.min(cells - 1))
        }
        Step::Down => next.map_or(at, |(r, cells)| (r, column.min(cells - 1))),
        Step::First => first_cell(rows).unwrap_or(at),
        Step::Last => last_cell(rows).unwrap_or(at),
    })
}

/// Add `name` to the front of `recent`, keeping at most `limit`. A name already there keeps its
/// place, so the recent row never moves under the pointer that clicked it.
fn remember(recent: &mut Vec<SharedString>, name: &SharedString, limit: usize) {
    if !recent.contains(name) {
        recent.insert(0, name.clone());
        recent.truncate(limit);
    }
}

/// Height of a grid of `rows` rows: as tall as they are up to [`MAX_GRID_HEIGHT`], beyond which the
/// grid scrolls; two rows' worth for the line saying that nothing matches.
fn grid_height(rows: usize) -> f32 {
    if rows == 0 {
        2. * CELL
    } else {
        (rows as f32 * CELL).min(MAX_GRID_HEIGHT)
    }
}

impl IconPicker {
    fn render_rows(
        &self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        // The keys' cell wears the focus ring only while the grid has the focus.
        let ring = if self.grid_focus.is_focused(window) {
            theme.ring
        } else {
            theme.transparent
        };
        let (radius, transparent, foreground) = (theme.radius, theme.transparent, theme.foreground);
        let (hover, hover_foreground) = (theme.accent, theme.accent_foreground);
        let (primary, primary_hover, primary_foreground) =
            (theme.primary, theme.primary_hover, theme.primary_foreground);
        let mut elements = Vec::with_capacity(range.len());
        for index in range.filter(|&index| index < self.rows.len()) {
            elements.push(match &self.rows[index] {
                GridRow::Header(label) => h_flex()
                    .id(("icon-picker-heading", index))
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label(label.clone())
                    .h(px(CELL))
                    .items_end()
                    .pb_1()
                    .px_1()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(muted)
                    .child(label.clone())
                    .into_any_element(),
                GridRow::Cells(cells) => h_flex()
                    .h(px(CELL))
                    .children(cells.iter().enumerate().map(|(column, &ix)| {
                        let icon = &self.icons[ix];
                        let name = icon.name.clone();
                        let tooltip = name.clone();
                        let selected = self.selected.as_ref() == Some(&icon.name);
                        let active = self.active == Some((index, column));
                        // The current icon is filled (a tint alone is faint in some dark
                        // themes); the keys' cell has a ring, so the two never look alike.
                        let (fill, fill_hover, color, color_hover) = if selected {
                            (
                                primary,
                                primary_hover,
                                primary_foreground,
                                primary_foreground,
                            )
                        } else {
                            (transparent, hover, foreground, hover_foreground)
                        };
                        div()
                            .id(("icon-cell", index * COLUMNS + column))
                            .role(Role::ListBoxOption)
                            .aria_label(name)
                            .aria_selected(selected)
                            .when(active, |cell| cell.aria_active_descendant())
                            .size(px(CELL))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(radius)
                            .border_2()
                            .border_color(if active { ring } else { transparent })
                            .bg(fill)
                            .text_color(color)
                            .hover(move |style| style.bg(fill_hover).text_color(color_hover))
                            .tooltip(move |window, cx| {
                                Tooltip::new(tooltip.clone()).build(window, cx)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.active = Some((index, column));
                                this.choose(ix, cx);
                            }))
                            .child(Icon::new(icon.icon).size_4())
                    }))
                    .into_any_element(),
            });
        }
        elements
    }

    fn render_grid(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.rows.is_empty() {
            let query = self.query.read(cx).value();
            let empty: SharedString = format!("No icons match “{}”", query.trim()).into();
            return h_flex()
                .id("icon-picker-empty")
                .role(Role::Status)
                .aria_label(empty.clone())
                .h(px(grid_height(0)))
                .justify_center()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(empty)
                .into_any_element();
        }
        div()
            .id("icon-picker-grid-frame")
            .role(Role::ListBox)
            .aria_label(GRID_LABEL)
            .track_focus(&self.grid_focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.on_grid_key(event, window, cx)
            }))
            // A host that binds Enter (a dialog's Confirm) still lets the grid choose.
            .on_action(cx.listener(|this, _: &Confirm, _, cx| this.choose_active(cx)))
            .w_full()
            .child(
                div()
                    .relative()
                    .h(px(grid_height(self.rows.len())))
                    .w_full()
                    .child(
                        uniform_list(
                            "icon-picker-grid",
                            self.rows.len(),
                            cx.processor(|this, range: Range<usize>, window, cx| {
                                this.render_rows(range, window, cx)
                            }),
                        )
                        .size_full()
                        .track_scroll(&self.scroll),
                    )
                    .vertical_scrollbar(&self.scroll),
            )
            .into_any_element()
    }
}

impl Render for IconPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .gap_2()
            // Down in the search field enters the grid before the field moves its caret.
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                if this.active.is_some() && this.query.focus_handle(cx).is_focused(window) {
                    cx.stop_propagation();
                    this.enter_grid(window, cx);
                }
            }))
            .child(
                Input::new(&self.query)
                    .small()
                    .cleanable(true)
                    .aria_label(SEARCH_LABEL)
                    .prefix(Icon::new(IconName::Search).small().text_color(muted)),
            )
            .child(self.render_grid(cx))
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the glob would bring in GPUI's `test` attribute in place of the built-in one.
    use super::{
        CELL, GridRow, IconChoice, MAX_GRID_HEIGHT, Step, first_cell, grid_height, grid_rows,
        locate, move_cursor, remember, search_icons,
    };
    use gpui_kit::SharedString;
    use gpui_kit::assets::IconName;

    fn icon(name: &'static str, keywords: &[&'static str]) -> IconChoice {
        IconChoice {
            name: name.into(),
            icon: IconName::Star,
            keywords: keywords.iter().map(|&k| k.into()).collect(),
        }
    }

    #[test]
    fn the_grid_is_as_tall_as_its_rows_until_it_scrolls() {
        // A match: its header and one row of cells.
        assert_eq!(grid_height(2), 2. * CELL);
        assert_eq!(grid_height(7), MAX_GRID_HEIGHT);
        assert_eq!(grid_height(40), MAX_GRID_HEIGHT);
        // Nothing matches: room for the line that says so.
        assert_eq!(grid_height(0), 2. * CELL);
    }

    fn icons() -> Vec<IconChoice> {
        vec![
            icon("book-open", &["read", "manual"]),
            icon("notebook", &["journal"]),
            icon("rocket", &["launch", "ship"]),
            icon("book", &["library"]),
            icon("ship", &["boat"]),
        ]
    }

    #[test]
    fn name_matches_come_before_keyword_matches() {
        assert_eq!(search_icons(&icons(), "book"), [0, 1, 3]);
        assert_eq!(search_icons(&icons(), "ship"), [4, 2]);
        assert_eq!(search_icons(&icons(), "READ"), [0]);
    }

    #[test]
    fn every_word_must_match_and_kebab_queries_split() {
        assert_eq!(search_icons(&icons(), "open book"), [0]);
        assert_eq!(search_icons(&icons(), "book_open"), [0]);
        // One word in the name, the other in a keyword.
        assert_eq!(search_icons(&icons(), "book manual"), [0]);
        assert!(search_icons(&icons(), "book boat").is_empty());
        assert!(search_icons(&icons(), " - ").is_empty());
    }

    #[test]
    fn grid_rows_chunk_sections_and_skip_empty_ones() {
        let rows = grid_rows(
            vec![
                (Some("Recent".into()), Vec::new()),
                (Some("Icons".into()), vec![0, 1, 2, 3, 4]),
                (None, vec![5]),
            ],
            2,
        );
        assert_eq!(
            rows,
            [
                GridRow::Header("Icons".into()),
                GridRow::Cells(vec![0, 1]),
                GridRow::Cells(vec![2, 3]),
                GridRow::Cells(vec![4]),
                GridRow::Cells(vec![5]),
            ]
        );
    }

    #[test]
    fn a_new_recent_icon_goes_first_and_a_known_one_stays_put() {
        let mut recent: Vec<SharedString> = vec!["a".into(), "b".into(), "c".into()];
        remember(&mut recent, &"d".into(), 3);
        assert_eq!(recent, ["d", "a", "b"]);
        remember(&mut recent, &"b".into(), 3);
        assert_eq!(recent, ["d", "a", "b"]);
    }

    /// Recent: [7, 2]; Icons: [0, 1, 2], [3, 4, 5], [6].
    fn grid() -> Vec<GridRow> {
        grid_rows(
            vec![
                (Some("Recent".into()), vec![7, 2]),
                (Some("Icons".into()), (0..7).collect()),
            ],
            3,
        )
    }

    #[test]
    fn the_keys_start_on_the_first_cell_past_its_header() {
        assert_eq!(first_cell(&grid()), Some((1, 0)));
        assert_eq!(first_cell(&[]), None);
    }

    #[test]
    fn left_and_right_run_on_across_rows_and_headers() {
        let rows = grid();
        assert_eq!(move_cursor(&rows, (1, 1), Step::Right), Some((3, 0)));
        assert_eq!(move_cursor(&rows, (3, 0), Step::Left), Some((1, 1)));
        assert_eq!(move_cursor(&rows, (3, 2), Step::Right), Some((4, 0)));
        // The ends hold.
        assert_eq!(move_cursor(&rows, (1, 0), Step::Left), Some((1, 0)));
        assert_eq!(move_cursor(&rows, (5, 0), Step::Right), Some((5, 0)));
    }

    #[test]
    fn up_and_down_keep_the_column_and_up_from_the_top_leaves_the_grid() {
        let rows = grid();
        assert_eq!(move_cursor(&rows, (3, 1), Step::Down), Some((4, 1)));
        // A shorter row: its last cell.
        assert_eq!(move_cursor(&rows, (4, 2), Step::Down), Some((5, 0)));
        assert_eq!(move_cursor(&rows, (3, 2), Step::Up), Some((1, 1)));
        assert_eq!(move_cursor(&rows, (5, 0), Step::Down), Some((5, 0)));
        assert_eq!(move_cursor(&rows, (1, 1), Step::Up), None);
        assert_eq!(move_cursor(&rows, (4, 1), Step::First), Some((1, 0)));
        assert_eq!(move_cursor(&rows, (1, 1), Step::Last), Some((5, 0)));
    }

    #[test]
    fn the_keys_follow_an_icon_to_its_nearest_place() {
        let rows = grid();
        // Icon 2 is in the Recent row and in the first row of Icons.
        assert_eq!(locate(&rows, 2, 1), Some((1, 1)));
        assert_eq!(locate(&rows, 2, 4), Some((3, 2)));
        assert_eq!(locate(&rows, 9, 1), None);
    }
}
