//! Icon picker: a search field over a scrolling grid of icons, with a row of recently chosen icons
//! and the current icon marked; it reports the name of the icon chosen.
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
//! - `PLACEHOLDER`, `RECENT`, `ALL_ICONS`, `MATCHES`, the empty text: the wording.
//! - To close a dialog or popover on a choice, close it in the `Chosen` handler; to clear the
//!   icon, give the host a Remove button beside the picker.
//!
//! # Keys
//!
//! Typing filters the grid; Enter chooses the first match while a query is typed (in the browser
//! the GPUI web platform delivers Enter twice, which chooses the same icon twice). Cells take
//! clicks; a cell's tooltip names its icon.

use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, FontWeight, IntoElement,
    ParentElement as _, Render, ScrollStrategy, SharedString, Styled as _, Subscription,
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
    /// A cell was clicked, or Enter chose the first match: the icon's name.
    Chosen(SharedString),
}

/// One row of the grid: a section header or up to [`COLUMNS`] cells (indices into the icons).
#[derive(Clone, Debug, PartialEq, Eq)]
enum GridRow {
    Header(SharedString),
    Cells(Vec<usize>),
}

pub struct IconPicker {
    icons: Vec<IconChoice>,
    selected: Option<SharedString>,
    recent: Vec<SharedString>,
    query: Entity<InputState>,
    rows: Vec<GridRow>,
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
                this.rebuild(cx);
                this.scroll.scroll_to_item(0, ScrollStrategy::Top);
            }
            InputEvent::PressEnter { .. } => this.choose_first(cx),
            InputEvent::Focus | InputEvent::Blur => {}
        });
        let mut picker = Self {
            icons,
            selected,
            recent,
            query,
            rows: Vec::new(),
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
        self.rebuild(cx);
    }

    /// Focus the search field.
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.query.update(cx, |input, cx| input.focus(window, cx));
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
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
        cx.notify();
    }

    fn choose(&mut self, ix: usize, cx: &mut Context<Self>) {
        let name = self.icons[ix].name.clone();
        self.selected = Some(name.clone());
        remember(&mut self.recent, &name, RECENT_LIMIT);
        self.rebuild(cx);
        cx.emit(IconPickerEvent::Chosen(name));
    }

    fn choose_first(&mut self, cx: &mut Context<Self>) {
        if self.query.read(cx).value().trim().is_empty() {
            return;
        }
        let first = self.rows.iter().find_map(|row| match row {
            GridRow::Cells(cells) => cells.first().copied(),
            GridRow::Header(_) => None,
        });
        if let Some(ix) = first {
            self.choose(ix, cx);
        }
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
    fn render_rows(&self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let muted = cx.theme().muted_foreground;
        let mut elements = Vec::with_capacity(range.len());
        for index in range.filter(|&index| index < self.rows.len()) {
            elements.push(match &self.rows[index] {
                GridRow::Header(label) => h_flex()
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
                        let selected = self.selected.as_ref() == Some(&icon.name);
                        // The chosen cell is filled: a ghost button's selected tint is faint in
                        // the Kit's dark theme.
                        Button::new(("icon-cell", index * COLUMNS + column))
                            .map(|cell| {
                                if selected {
                                    cell.primary()
                                } else {
                                    cell.ghost()
                                }
                            })
                            .with_size(px(CELL))
                            .icon(Icon::new(icon.icon))
                            .tooltip(icon.name.clone())
                            .selected(selected)
                            .on_click(cx.listener(move |this, _, _, cx| this.choose(ix, cx)))
                    }))
                    .into_any_element(),
            });
        }
        elements
    }

    fn render_grid(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.rows.is_empty() {
            let query = self.query.read(cx).value();
            return h_flex()
                .h(px(grid_height(0)))
                .justify_center()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(format!("No icons match “{}”", query.trim()))
                .into_any_element();
        }
        div()
            .relative()
            .h(px(grid_height(self.rows.len())))
            .w_full()
            .child(
                uniform_list(
                    "icon-picker-grid",
                    self.rows.len(),
                    cx.processor(|this, range: Range<usize>, _, cx| this.render_rows(range, cx)),
                )
                .size_full()
                .track_scroll(&self.scroll),
            )
            .vertical_scrollbar(&self.scroll)
            .into_any_element()
    }
}

impl Render for IconPicker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .gap_2()
            .child(
                Input::new(&self.query)
                    .small()
                    .cleanable(true)
                    .prefix(Icon::new(IconName::Search).small().text_color(muted)),
            )
            .child(self.render_grid(cx))
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the glob would bring in GPUI's `test` attribute in place of the built-in one.
    use super::{
        CELL, GridRow, IconChoice, MAX_GRID_HEIGHT, grid_height, grid_rows, remember, search_icons,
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
}
