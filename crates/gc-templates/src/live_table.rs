//! Live table: a virtualized table over rows the application owns and replaces as its data
//! changes, on the Kit's `DataTable`. It draws only the rows in view, so a frame costs the same
//! at forty rows and at a hundred thousand.
//!
//! The table never holds rows. It reads them through a [`RowSource`] the application implements
//! over its own immutable snapshot, and is handed a new source when new data arrives
//! ([`LiveTable::set_rows`]): the scroll position stays, and the selection follows its row id.
//! Sorting and filtering are the application's: a header click asks for a sort
//! ([`LiveTableEvent::SortRequested`]) and the application sends rows already in that order.
//!
//! # Use
//!
//! `data-table-page` holds a few hundred plain rows itself and searches, sorts, pages and
//! multi-selects them. This template is for rows that are many (up to hundreds of thousands),
//! live (replaced while a person reads them) or sorted and filtered by the application: it reads
//! them in place, scrolls instead of paging, and selects one row.
//!
//! ```ignore
//! let table = cx.new(|cx| {
//!     LiveTable::new("Jobs", columns, Rc::new(rows), EmptyState::Arriving, window, cx)
//! });
//! cx.subscribe(&table, |this, _, event: &LiveTableEvent, cx| match event {
//!     LiveTableEvent::SortRequested { column, direction } => this.sort(*column, *direction, cx),
//!     LiveTableEvent::RowSelected { id } => this.show_details(id.clone(), cx),
//!     LiveTableEvent::SelectionCleared => this.hide_details(cx),
//!     LiveTableEvent::RowActivated { id } => this.open(id.clone(), cx),
//!     LiveTableEvent::LinkActivated { id, column } => this.follow(id.clone(), *column, cx),
//! })
//! .detach();
//! // New data: swap the source (O(1)); the scroll position and the selection stay.
//! table.update(cx, |table, cx| table.set_rows(Rc::new(snapshot_rows), cx));
//!
//! impl RowSource for SnapshotRows {
//!     // … len, row_id, index_of, cell, tone, link …
//!     // Measured when the snapshot was built, read in O(1).
//!     fn column_chars(&self, column: usize) -> Option<usize> {
//!         Some(self.snapshot.column_text_chars(column))
//!     }
//! }
//! ```
//!
//! Mount it in a sized region under the Kit's `Root` (`gpui_kit::open_window` sets that up); it
//! fills that region. Icons are the Kit's default `gpui_kit::assets::IconName`s. The first
//! column's text starts and the last column's ends [`INSET`] rems from the region's edges: give
//! a toolbar over the table that horizontal padding, so their text lines up.
//!
//! Describe a column by what it holds (every flag not named here `false`):
//!
//! - Text of any length (names, paths): [`ColumnKind::Text`], `width: None` or a minimum. The
//!   one read first (a name) is `primary: true`: it takes the spare width and keeps its width
//!   longest when the table is narrow.
//! - Text that stays short (`2/3`, `Running`, `4 (5m ago)`): [`ColumnKind::Short`]; counts:
//!   [`ColumnKind::Number`]; times shown as ages: [`ColumnKind::Age`]; all `width: None`.
//! - `quiet: true`: the column qualifies the row (the folder or namespace it is in); its text
//!   is muted.
//!
//! [`RowSource::column_chars`] says how long a column's text runs: the most characters among its
//! cells (an upper bound will do; a note counts as [`cell_chars`] says), measured off the UI
//! thread when the snapshot is built and answered in O(1). The table reads it once per
//! [`LiveTable::set_rows`] and never measures a row. Without hints, a `Short` column needs the
//! `width` its longest usual value takes (`Waiting for review`: `Some(170.)`), and a `Text`
//! column starts at 120.
//!
//! A cell's [`Tone`] ([`RowSource::tone`]) shows as its column's [`ToneMark`] says. A status
//! (`ToneMark::Dot`) is a dot and its word, never a colour alone; its text keeps the body colour
//! unless it fails (danger, its dot too) or is finished (muted), so with tones in several
//! columns a failure is the one thing that stands out. A count (`ToneMark::Text`) has no dot: a
//! warning or failure colours its text in medium weight, a finished one is muted. A note
//! ([`RowSource::note`]: `(5m ago)` after a restart count) follows the text, muted, as a caption.
//!
//! A link ([`RowSource::link`]: a Node column naming the node a pod runs on) is drawn as the
//! Kit's `Link` draws one: the link colour (a tone's or a quiet column's colour wins) over the
//! link's underline, a hand over it. A click on its text emits [`LiveTableEvent::LinkActivated`]
//! (the row's id and the column) and neither selects nor activates the row; a click beside the
//! text is a click on the row. The application opens what the link names.
//!
//! # Column widths
//!
//! A character is the advance of the theme's font at the cells' (base) size, measured again only
//! when the font or the window's text size changes (`advance` in the width functions); a header
//! title is smaller (`heading`, `text_sm`), `HEADER_TEXT` of that ([`title_width`]). Widths count
//! a column's cell padding, not the table's inset, which the first and last columns add.
//!
//! No column is ever narrower than its title, sort arrow and padding ([`fit_widths`]). Each
//! starts at its natural width ([`natural_width`]): with a hint its content's, never under its
//! title or `width` and never over 360 px (one long value cannot starve the others); without, its
//! `width` or the kind's default. Spare width goes to the primary column up to its whole content
//! (all of it without a hint), then to text the 360 px cap cuts; the rest stays empty after the
//! last column. A table without a primary column gives it to text the cap cuts, then to its
//! `Text` columns, which so end flush with its edge. When the columns do not fit, `Text` columns
//! give width back, the widest first, down to [`text_minimum`] (72 px or `width`, never under the
//! title), their text cut with an ellipsis; the primary column gives last. Short columns, numbers
//! and ages stay whole; past that the table scrolls sideways. A cell that may be cut shows its
//! text whole in a tooltip. In a column where a visible cell has carried a dot, every cell keeps
//! the dot's room, so the text stays aligned.
//!
//! # Content hints over time
//!
//! Hints follow live data and the columns must not twitch with it ([`settle_hint`]): a longer
//! hint takes effect at once; a shorter one only when shorter by four characters and a quarter of
//! the held one, or when [`LiveTable::set_columns`] brings other titles. A source without rows
//! or hints leaves the held hints. No hint re-fits the columns during a drag; a width a person
//! set wins over any hint.
//!
//! # Dragging an edge
//!
//! The edge stays under the pointer, during the drag and after it; while the pointer moves only
//! the dragged column changes. On release ([`drag_edge`]) it keeps the width the edge gave it
//! (never under its title) and every column to its left keeps its width. The columns to its right
//! that no person sized are fitted again into the room right of the edge by the rules above,
//! giving back down to their natural widths (`Text` to their minimums), else the table scrolls
//! sideways; what they leave stays empty. Dragging the last column wider takes that room, then
//! scrolls. These widths are kept by column title across new rows, hints, columns and window
//! sizes, never drawn narrower than the title in the font in use.
//!
//! # Rows
//!
//! A row, the header and a skeleton row are `ROW_HEIGHT` rems tall (28 px at a 14 px base size,
//! 32 px at 16 px), read from the window's rem size on every layout: another base size changes
//! the row height, the rows in view, the inset and the column widths together.
//!
//! # Adapt
//!
//! - [`ColumnKind`] and [`align`]: numbers and ages are flush right, text flush left.
//! - [`column_width`], [`natural_width`], [`text_minimum`], [`fit_widths`]: the starting widths
//!   and who takes and gives width; [`settle_hint`]: when a changed hint moves the columns;
//!   `ADVANCE_SAMPLE`: the characters whose average advance sizes the columns; `HEADER_TEXT`.
//! - [`Tone`] and [`ToneMark`]: a dot's colours and which tones recolour the text.
//! - [`next_sort`]: the order a header click cycles through (none, descending, ascending).
//! - [`EmptyState`]: skeleton rows while the rows arrive, a notice for no rows and for no match;
//!   the copy (`LOADING_LABEL`, the sort descriptions) is in constants.
//! - Type: cells are body text, notes `caption` (`text_xs`, muted), headers `heading`
//!   (`text_sm`, medium, muted; the sorted column's in the text colour). Every column but `Text`
//!   ([`tabular`]) draws its digits in tabular figures, so counts, ages and `2/3` line up from
//!   row to row and a live value that changes does not shift its neighbours.
//! - The frame is square and the table's own: the Kit's rounded border does not clip the
//!   header's fill. No dividers between titles: an edge's grip shows a line on hover. A row's
//!   line is the border at `ROW_LINE` opacity between the insets; hover and selection fills run
//!   edge to edge. [`INSET`] keeps text clear of the Kit's overlay scrollbar, so nothing moves
//!   when it shows.
//!
//! # Keys
//!
//! Click a row to select it; Up, Down, Home, End, Page Up and Page Down move the selection,
//! which stops at either end; Escape clears it. Enter on the selected row, or a double click on
//! a row, activates it ([`LiveTableEvent::RowActivated`]). Right and Left walk the links of the
//! selected row while it is in view ([`walk_link`]), a focus ring on the link walked to, Left from
//! the first back to the row; Enter then activates the link instead. Moving the selection or new
//! column titles end the walk. (Right and Left are the keys the Kit's table binds to its next and
//! previous column, Tab and Shift-Tab too in Kit 0.8; elsewhere they go on to it.) Click a header
//! for the next sort order (the sorted column shows an arrow); drag the edge between two headers
//! to resize the column on its left, down to its title's width.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::actions::{SelectNextColumn, SelectPrevColumn};
use gpui_kit::component::empty::{
    Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle,
};
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::table::{Column, DataTable, TableDelegate, TableEvent, TableState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, Size, ThemeStyled as _,
    VirtualListScrollHandle, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Div, DragMoveEvent, Edges, EmptyView, Entity,
    EntityId, EventEmitter, Focusable as _, FontFeatures, FontWeight, InteractiveElement as _,
    IntoElement, KeyDownEvent, Keystroke, MouseButton, MouseUpEvent, ParentElement as _, Pixels,
    Render, Role, ScrollStrategy, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Subscription, TextRun, WeakEntity, Window, container_query, div, font, px, rems,
};

/// The room between the table's edges and the text of its first and last columns, in rems
/// (17.5 px at a 14 px base size). The Kit's overlay scrollbar draws in it (its thumb ends 12 px
/// from the edge), so it never covers the last column. A toolbar over the table takes it as its
/// horizontal padding.
pub const INSET: f32 = 1.25;

/// The border of the frame around the table's columns, on either side.
const TABLE_BORDER: f32 = 1.;
/// Height of a row, of the header and of a skeleton row, in rems: the Kit's medium table row
/// (32 px) at a 16 px rem, 28 px at a 14 px one, so it follows the theme's base size.
const ROW_HEIGHT: f32 = 2.;
/// The Kit's medium cell padding.
const CELL_PADDING_X: f32 = 8.;
const CELL_PADDING_Y: f32 = 4.;
/// The line under a row: the frame's border colour at this opacity, lighter than the frame.
const ROW_LINE: f32 = 0.6;
/// The grip on a header's right edge that drags the edge, in rems: its width (the hit area)
/// and the width of the line it shows on hover and while dragged (its cue).
const EDGE_GRIP: f32 = 0.375;
const EDGE_CUE: f32 = 0.125;
/// How far a note sits below the middle of its cell, in rems, so that its baseline meets its
/// text's: centred, the smaller caption's baseline is higher by about this much.
const NOTE_DROP: f32 = 0.09;
/// Diameter of a cell's status dot, and the room it takes with its gap.
const TONE_DOT: f32 = 6.;
const TONE_ROOM: f32 = 12.;
/// Width of the bar on the leading edge of the selected row.
const SELECTED_BAR: f32 = 2.;
/// The underline of a link: the link colour at this opacity, as the Kit's `Link` draws it.
const LINK_LINE: f32 = 0.5;
/// The narrowest a character of a cell draws, as a part of the font's measured advance: a cell
/// whose text needs more room than this allows may be cut, and carries its whole text as a
/// tooltip.
const CUT_ADVANCE: f32 = 0.8125;

/// Minimum of a text column given no width and no content hint.
const TEXT_WIDTH: f32 = 120.;
/// Width of a number column given no width and no content hint.
const NUMBER_WIDTH: f32 = 96.;
/// Width of an age column given no width and no content hint.
const AGE_WIDTH: f32 = 88.;
/// What a header holds besides its title: the cell padding, the sort arrow and its gap, and a
/// few pixels to spare.
const HEADER_CHROME: f32 = 40.;
/// The header's text size as a part of the cells' (`text_sm` of the base size: the `heading`
/// role). A title's characters advance this part of a cell's.
const HEADER_TEXT: f32 = 0.875;
/// What a cell holds besides its text: the padding on both sides, a status dot with its gap,
/// and a few pixels to spare.
const CELL_CHROME: f32 = 34.;
/// The widest natural width a content hint gives a column, so that one long value cannot
/// starve the other columns. Text cut by it is the first to get spare width back.
const CONTENT_CAP: f32 = 360.;
/// A held content hint shrinks only when the new one is at least this many characters shorter…
const SHRINK_CHARS: usize = 4;
/// …and at least this part of the held one shorter (one quarter).
const SHRINK_DIVISOR: usize = 4;
/// The narrowest a text column becomes before the table scrolls sideways: a few characters and
/// an ellipsis, enough to tell rows apart. Never narrower than its header title.
const TEXT_FLOOR: f32 = 72.;
/// The characters the primary column keeps before the table scrolls sideways (when its content
/// is that long): enough of a name to tell one object from the next.
const PRIMARY_KEEPS: usize = 24;

/// The text whose average advance sizes the columns: the characters of names (lowercase
/// letters, digits and `-`), what the widest columns hold. Their average is within a pixel per
/// character of real names, states and counts in the themes' fonts; a cell's padding covers the
/// rest.
const ADVANCE_SAMPLE: &str = "abcdefghijklmnopqrstuvwxyz0123456789-";
/// The advance before the first measurement.
const UNMEASURED_ADVANCE: f32 = 8.;

/// Skeleton rows drawn while the rows arrive: enough to fill a tall window.
const SKELETON_ROWS: usize = 28;
/// The height of a skeleton bar, in rems: about a line of the cells' lowercase text.
const SKELETON_BAR_HEIGHT: f32 = 0.625;
/// The shortest skeleton bar, and the longest one in a number or age column.
const SKELETON_BAR_MIN: f32 = 16.;
const SKELETON_NUMBER_MAX: f32 = 44.;
/// The longest skeleton bar of a text column: about a long name, however wide the column.
const SKELETON_TEXT_MAX: f32 = 300.;
/// Lengths of skeleton bars as parts of their cell, cycled so rows do not look alike.
const SKELETON_FRACTIONS: [f32; 7] = [0.62, 0.84, 0.48, 0.74, 0.56, 0.9, 0.68];

const LOADING_LABEL: &str = "Loading rows";
const SORTED_ASCENDING: &str = "Sorted ascending";
const SORTED_DESCENDING: &str = "Sorted descending";
/// Prefix of a row's accessibility id; the row's id follows.
const ROW_ACCESSIBILITY_PREFIX: &str = "live-table.row.";

/// What a column holds: its alignment, its minimum width and whether it takes spare width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnKind {
    /// Text of any length (a name); takes a share of the spare width.
    Text,
    /// Text that stays short whatever the row (`2/3`, `Running`); keeps its natural width.
    Short,
    Number,
    /// A time shown as an age or a duration, e.g. `5d3h`.
    Age,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDirection {
    Ascending,
    Descending,
}

/// Where a column's content sits in its cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    End,
}

/// One column, in display order.
#[derive(Clone, Debug, PartialEq)]
pub struct ColumnSpec {
    pub title: SharedString,
    pub kind: ColumnKind,
    /// The order the rows are in, if they are sorted by this column.
    pub sort: Option<SortDirection>,
    /// Logical pixels: the column's minimum. `None` takes the column's content hint, or
    /// [`column_width`]'s default for the kind when the source gives none.
    pub width: Option<f32>,
    /// The column read first (a name): it takes the spare width and, when the table is narrow,
    /// gives width last, keeping 24 characters ([`fit_widths`]). At most one column says so.
    pub primary: bool,
    /// The column qualifies the row (its namespace or folder): its text is drawn muted.
    pub quiet: bool,
    /// How a toned cell of this column shows its tone.
    pub mark: ToneMark,
}

/// The status a cell shows: the colour of its dot or its text ([`ToneMark`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// No dot, the text's own colour.
    Plain,
    /// Text in the muted text colour (and a muted dot): finished, not running.
    Muted,
    /// A dot in the theme's success colour.
    Success,
    /// The theme's warning colour: not there yet (pending, queued), or a count getting high.
    Warning,
    /// Text of medium weight in the theme's danger colour (and its dot): needs a person.
    Danger,
}

/// How a toned cell of a column shows its [`Tone`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToneMark {
    /// A dot before the word, for a status (`Running`): only failing or finished text recolours.
    Dot,
    /// No dot nor its room, for a count (`12`): warning and danger colour it in medium weight.
    Text,
}

/// The rows of one snapshot, read in place. Every method is called for rows in view only,
/// except [`RowSource::len`], [`RowSource::index_of`] and [`RowSource::column_chars`].
pub trait RowSource {
    fn len(&self) -> usize;

    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The row's stable id (a database key, a uuid): the selection follows it across sources.
    fn row_id(&self, row: usize) -> SharedString;

    /// The position of the row with this id, if it is in the source. Must not scan the rows: it
    /// is called on every [`LiveTable::set_rows`] while a row is selected.
    fn index_of(&self, id: &str) -> Option<usize>;

    /// The text of one cell, already formatted (`2/3`, `5d3h`, `12`).
    fn cell(&self, row: usize, column: usize) -> SharedString;

    /// The status of one cell; plain unless the column shows a status.
    fn tone(&self, _row: usize, _column: usize) -> Tone {
        Tone::Plain
    }

    /// The content hint of a column ([`cell_chars`] per cell), measured with the snapshot. Read
    /// once per column on every [`LiveTable::set_rows`], it must not scan the rows. `None`: none.
    fn column_chars(&self, _column: usize) -> Option<usize> {
        None
    }

    /// What follows the cell's text, muted and smaller (`(48s ago)` after `12`); empty for none.
    fn note(&self, _row: usize, _column: usize) -> SharedString {
        SharedString::default()
    }

    /// Whether the cell is a link ([`LiveTableEvent::LinkActivated`]); one without text never is.
    fn link(&self, _row: usize, _column: usize) -> bool {
        false
    }
}

/// A cell's count in a content hint: its text, and a space and its note when it has one.
pub fn cell_chars(text: &str, note: &str) -> usize {
    let note = note.chars().count();
    text.chars().count() + if note > 0 { note + 1 } else { 0 }
}

/// A message in place of the rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub title: SharedString,
    pub detail: SharedString,
}

/// What the table shows while its source has no rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmptyState {
    /// The rows are still arriving: skeleton rows on the columns, under the real header.
    Arriving,
    /// The list is complete and has no rows.
    NoRows(Notice),
    /// The list has rows, but none matches the filter.
    NoMatch(Notice),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiveTableEvent {
    /// A header was clicked: send the rows in this order (`None`: the source's own), then columns.
    SortRequested {
        column: usize,
        direction: Option<SortDirection>,
    },
    /// A click or a key selected the row with this id.
    RowSelected { id: SharedString },
    /// Escape cleared the selection.
    SelectionCleared,
    /// Enter on the selected row, or a double click on a row: open the row with this id.
    RowActivated { id: SharedString },
    /// A click on a link cell's text, or Enter on the link walked to: open what the link in
    /// column `column` of the row with this id names. The row is neither selected nor activated.
    LinkActivated { id: SharedString, column: usize },
}

/// Numbers and ages are flush right, so their digits and units line up; text is flush left.
pub fn align(kind: ColumnKind) -> Align {
    match kind {
        ColumnKind::Text | ColumnKind::Short => Align::Start,
        ColumnKind::Number | ColumnKind::Age => Align::End,
    }
}

/// The sort a header click asks for: none, then descending, then ascending, then none again.
pub fn next_sort(current: Option<SortDirection>) -> Option<SortDirection> {
    match current {
        None => Some(SortDirection::Descending),
        Some(SortDirection::Descending) => Some(SortDirection::Ascending),
        Some(SortDirection::Ascending) => None,
    }
}

/// Where the selection goes when the rows are replaced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restore {
    /// Nothing was selected.
    Nothing,
    /// The selected row is at this position of the new rows.
    At(usize),
    /// The selected row is gone.
    Gone,
}

/// The selected row's position in `rows`, by its id.
pub fn restore_selection(selected: Option<&str>, rows: &dyn RowSource) -> Restore {
    match selected {
        None => Restore::Nothing,
        Some(id) => rows
            .index_of(id)
            .filter(|ix| *ix < rows.len())
            .map_or(Restore::Gone, Restore::At),
    }
}

/// The id a selection of row `row` newly selects: `None` out of range or already selected.
pub fn newly_selected(
    selected: Option<&str>,
    row: usize,
    rows: &dyn RowSource,
) -> Option<SharedString> {
    if row >= rows.len() {
        return None;
    }
    let id = rows.row_id(row);
    (selected != Some(id.as_ref())).then_some(id)
}

/// The id a double click on row `row` activates: `None` when the row is out of range.
pub fn activated_row(row: usize, rows: &dyn RowSource) -> Option<SharedString> {
    (row < rows.len()).then(|| rows.row_id(row))
}

/// Whether `keystroke` activates the selected row: Enter without a modifier.
pub fn activates(keystroke: &Keystroke) -> bool {
    keystroke.key == "enter" && !keystroke.modifiers.modified()
}

/// Whether cell `column` of row `row` is a link: the source says so and it has text.
fn is_link(rows: &dyn RowSource, row: usize, column: usize) -> bool {
    row < rows.len() && rows.link(row, column) && !rows.cell(row, column).is_empty()
}

/// What a click on the link of cell `column` of row `row` emits: `None` when it is no link.
pub fn link_event(row: usize, column: usize, rows: &dyn RowSource) -> Option<LiveTableEvent> {
    is_link(rows, row, column).then(|| LiveTableEvent::LinkActivated {
        id: rows.row_id(row),
        column,
    })
}

/// Where Right (`forward`) or Left takes a walk through row `row`'s links (of `columns`) from
/// column `from` (`None`: the row): to the next link or stay on the last; to the previous or row.
pub fn walk_link(
    rows: &dyn RowSource,
    (row, columns): (usize, usize),
    from: Option<usize>,
    forward: bool,
) -> Option<usize> {
    let mut links = (0..columns).filter(|col| is_link(rows, row, *col));
    match (from, forward) {
        (None, true) => links.next(),
        (Some(at), true) => links
            .find(|col| *col > at)
            .or(Some(at).filter(|at| is_link(rows, row, *at))),
        (Some(at), false) => links.take_while(|col| *col < at).last(),
        (None, false) => None,
    }
}

/// The selected row (`selected`) when it is in view: the only row a key reads the links of.
fn in_view(selected: Option<usize>, visible: &Range<usize>) -> Option<usize> {
    selected.filter(|row| visible.contains(row))
}

/// Whether two column lists name the same columns in the same order.
fn same_titles(a: &[ColumnSpec], b: &[ColumnSpec]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.title == b.title)
}

// The width model ("Column widths" to "Dragging an edge" above): pure functions of the columns,
// hints, widths a person set, the table's width and one character's advance in the font in use.

/// The narrowest a column may be, in whole pixels: its title (`HEADER_TEXT` of `advance` per
/// character), the sort arrow and padding. No fit and no drag goes below it.
pub fn title_width(spec: &ColumnSpec, advance: f32) -> f32 {
    (spec.title.chars().count() as f32 * advance * HEADER_TEXT).ceil() + HEADER_CHROME
}

/// A column's minimum without a hint: its `width` or the kind's default, never under its title.
pub fn column_width(spec: &ColumnSpec, advance: f32) -> f32 {
    let default = match spec.kind {
        ColumnKind::Text => TEXT_WIDTH,
        ColumnKind::Short => 0.,
        ColumnKind::Number => NUMBER_WIDTH,
        ColumnKind::Age => AGE_WIDTH,
    };
    spec.width
        .unwrap_or(default)
        .max(title_width(spec, advance))
}

/// The width `chars` characters read whole need, padding and a status dot included, in whole px.
pub fn content_width(chars: usize, advance: f32) -> f32 {
    (chars as f32 * advance).ceil() + CELL_CHROME
}

/// The width a column starts at: without a hint [`column_width`]; with one, its content's
/// [`content_width`], at most 360 px, never under its title or `width` (`2/3` stays narrow).
pub fn natural_width(spec: &ColumnSpec, chars: Option<usize>, advance: f32) -> f32 {
    match chars {
        None => column_width(spec, advance),
        Some(chars) => content_width(chars, advance)
            .min(CONTENT_CAP)
            .max(spec.width.unwrap_or(0.))
            .max(title_width(spec, advance)),
    }
}

/// The narrowest a `Text` column no person sized becomes before the table scrolls sideways: its
/// natural width, at most 72 px or `width` (the primary: 24 characters), never under the title.
pub fn text_minimum(spec: &ColumnSpec, chars: Option<usize>, advance: f32) -> f32 {
    let mut floor = TEXT_FLOOR.max(spec.width.unwrap_or(0.));
    if spec.primary {
        floor = floor.max(content_width(PRIMARY_KEEPS, advance));
    }
    natural_width(spec, chars, advance)
        .min(floor)
        .max(title_width(spec, advance))
}

/// The width of each column in a table `available` pixels wide, `advance` per character, by the
/// rules of "Column widths": a column a person sized keeps that width (`resized`, by title; never
/// under its title), every other starts at its [`natural_width`] (`content[ix]`: its hint). Spare
/// width goes in whole pixels that add up: past the primary column in proportion to what capped
/// columns miss, without one to the `Text` columns (every free column when none is `Text`) in
/// proportion to their natural widths. Width given back comes from the widest column first.
pub fn fit_widths(
    columns: &[ColumnSpec],
    content: &[Option<usize>],
    resized: &HashMap<SharedString, f32>,
    available: f32,
    advance: f32,
) -> Vec<f32> {
    let hint = |ix: usize| content.get(ix).copied().flatten();
    let free = |spec: &ColumnSpec| !resized.contains_key(&spec.title);
    let mut widths: Vec<f32> = columns
        .iter()
        .enumerate()
        .map(|(ix, spec)| {
            resized.get(&spec.title).map_or_else(
                || natural_width(spec, hint(ix), advance),
                |width| width.max(title_width(spec, advance)),
            )
        })
        .collect();
    let over = widths.iter().sum::<f32>() - available.floor();
    if over > 0. {
        // Only text columns no person sized give way, the primary one last; the others cannot
        // go below themselves.
        let floors = |widths: &[f32], primary: bool| -> Vec<f32> {
            columns
                .iter()
                .enumerate()
                .map(|(ix, spec)| match spec.kind {
                    ColumnKind::Text if free(spec) && (primary || !spec.primary) => {
                        text_minimum(spec, hint(ix), advance)
                    }
                    _ => widths[ix],
                })
                .collect()
        };
        let others = floors(&widths, false);
        let left = give_back(over.ceil(), &others, &mut widths);
        let all = floors(&widths, true);
        give_back(left, &all, &mut widths);
        return widths;
    }
    let mut spare = available.floor() - widths.iter().sum::<f32>();
    let mut missing: Vec<f32> = columns
        .iter()
        .enumerate()
        .map(|(ix, spec)| match hint(ix) {
            Some(chars) if free(spec) => (content_width(chars, advance) - widths[ix]).max(0.),
            _ => 0.,
        })
        .collect();
    let lead = columns.iter().position(|spec| spec.primary);
    if let Some(ix) = lead.filter(|ix| free(&columns[*ix])) {
        let wants = hint(ix).map_or(spare, |_| missing[ix]);
        let given = spare.min(wants).floor();
        widths[ix] += given;
        spare -= given;
        missing[ix] = 0.;
    }
    let owed = spare.min(missing.iter().sum());
    let spare = spare - share(owed, &missing, &mut widths);
    if lead.is_some() {
        return widths;
    }
    let text = columns
        .iter()
        .any(|spec| free(spec) && spec.kind == ColumnKind::Text);
    let weights: Vec<f32> = columns
        .iter()
        .enumerate()
        .map(|(ix, spec)| {
            let grows = free(spec) && (!text || spec.kind == ColumnKind::Text);
            if grows {
                natural_width(spec, hint(ix), advance)
            } else {
                0.
            }
        })
        .collect();
    share(spare, &weights, &mut widths);
    widths
}

/// Takes `amount` from `widths` a pixel at a time from the widest above its floor (the rightmost
/// of equals) until every column is at its floor; returns what it could not take.
fn give_back(amount: f32, floors: &[f32], widths: &mut [f32]) -> f32 {
    let mut left = amount;
    while left > 0. {
        let widest = widths
            .iter()
            .zip(floors)
            .enumerate()
            .filter(|(_, (width, floor))| width > floor)
            .max_by(|(_, (a, _)), (_, (b, _))| a.total_cmp(b))
            .map(|(ix, _)| ix);
        let Some(ix) = widest else {
            return left;
        };
        let step = left.min(1.).min(widths[ix] - floors[ix]);
        widths[ix] -= step;
        left -= step;
    }
    0.
}

/// Adds `amount` to `widths` in proportion to `weights`, in whole pixels of the running total
/// so that the shares add up; returns what it gave.
fn share(amount: f32, weights: &[f32], widths: &mut [f32]) -> f32 {
    let total: f32 = weights.iter().sum();
    if amount <= 0. || total <= 0. {
        return 0.;
    }
    let (mut seen, mut given) = (0., 0.);
    for (weight, width) in weights.iter().zip(widths) {
        if *weight > 0. {
            seen += weight;
            let upto = (amount * seen / total).floor();
            *width += upto - given;
            given = upto;
        }
    }
    given
}

/// What a drag of column `column`'s right edge to `width` leaves in `resized`: that width (rounded,
/// never under its [`title_width`]) and, for every column to its left, the width it is drawn at
/// (`widths`), so nothing left of the edge moves when [`fit_widths`] fits the ones to its right.
pub fn drag_edge(
    columns: &[ColumnSpec],
    widths: &[f32],
    (column, width): (usize, f32),
    advance: f32,
    resized: &mut HashMap<SharedString, f32>,
) {
    let Some(dragged) = columns.get(column) else {
        return;
    };
    for (spec, drawn) in columns.iter().zip(widths).take(column) {
        resized.insert(spec.title.clone(), *drawn);
    }
    resized.insert(
        dragged.title.clone(),
        width.round().max(title_width(dragged, advance)),
    );
}

/// The hint a column keeps holding `held` when its source reports `next`: a longer one at once, a
/// shorter one only by four characters and a quarter of `held`, the held one for none.
pub fn settle_hint(held: Option<usize>, next: Option<usize>) -> Option<usize> {
    match (held, next) {
        (Some(held), Some(next)) if next < held => {
            let margin = SHRINK_CHARS.max(held / SHRINK_DIVISOR);
            Some(if held - next >= margin { next } else { held })
        }
        (held, None) => held,
        (_, next) => next,
    }
}

/// Takes `source`'s content hints into `held` (one per column) through [`settle_hint`];
/// whether one changed. A source without rows says nothing about its columns and leaves them.
fn settle_hints(held: &mut [Option<usize>], source: &dyn RowSource) -> bool {
    if source.is_empty() {
        return false;
    }
    let mut changed = false;
    for (col, hint) in held.iter_mut().enumerate() {
        let next = settle_hint(*hint, source.column_chars(col));
        if next != *hint {
            *hint = next;
            changed = true;
        }
    }
    changed
}

/// One character's advance in the font in use, and the font and rem size it was measured for:
/// laid out again only when those change, read in O(1) on every other frame.
struct Advance {
    measured: Option<(SharedString, Pixels)>,
    width: f32,
}

impl Default for Advance {
    fn default() -> Self {
        Self {
            measured: None,
            width: UNMEASURED_ADVANCE,
        }
    }
}

impl Advance {
    /// Measures again when the theme's font or the window's text size changed; whether it changed.
    /// Medium weight (headers, alarming cells) is measured, so regular text has room to spare.
    fn update(&mut self, window: &Window, cx: &App) -> bool {
        let family = &cx.theme().font_family;
        let rem = window.rem_size();
        if self
            .measured
            .as_ref()
            .is_some_and(|(measured, size)| measured == family && *size == rem)
        {
            return false;
        }
        let mut sample = font(family.clone());
        sample.weight = FontWeight::MEDIUM;
        let run = TextRun {
            len: ADVANCE_SAMPLE.len(),
            font: sample,
            ..TextRun::default()
        };
        let line = window
            .text_system()
            .layout_line(ADVANCE_SAMPLE, rem, &[run], None);
        let width = f32::from(line.width) / ADVANCE_SAMPLE.chars().count() as f32;
        self.measured = Some((family.clone(), rem));
        let changed = width != self.width;
        self.width = width;
        changed
    }
}

// How a cell, a header, the skeleton and a notice are drawn.

/// How a cell shows its status: a dot before its text, and how its text reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ToneMarks {
    dot: bool,
    text: TextTone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TextTone {
    Normal,
    /// Muted: finished, not running, or a quiet column.
    Muted,
    /// Warning-coloured and medium weight: a count getting high.
    Warn,
    /// Danger-coloured and medium weight: needs a person.
    Alarm,
}

/// The quietest rendering that keeps a failure unmissable ([`ToneMark`]); a `quiet` column mutes.
fn tone_marks(tone: Tone, mark: ToneMark, quiet: bool) -> ToneMarks {
    let text = match (tone, mark) {
        (Tone::Danger, _) => TextTone::Alarm,
        (Tone::Warning, ToneMark::Text) => TextTone::Warn,
        (Tone::Muted, _) => TextTone::Muted,
        _ if quiet => TextTone::Muted,
        _ => TextTone::Normal,
    };
    let dot = mark == ToneMark::Dot && tone != Tone::Plain;
    ToneMarks { dot, text }
}

/// Whether text of `chars` characters may be cut in a column `width` wide (`dot`: a dot takes room
/// too). Errs towards `true`: a tooltip on text that fits costs nothing.
fn may_be_cut(chars: usize, width: f32, advance: f32, dot: bool) -> bool {
    let room = width - 2. * CELL_PADDING_X - if dot { TONE_ROOM } else { 0. };
    chars as f32 * advance * CUT_ADVANCE > room
}

/// The length of the skeleton bar of row `row`, column `col`, in a cell with `room` pixels
/// inside its padding: text bars vary, short-text bars are shorter, number bars stay short.
fn skeleton_bar(kind: ColumnKind, room: f32, row: usize, col: usize) -> f32 {
    let fraction = SKELETON_FRACTIONS[(row * 3 + col * 5) % SKELETON_FRACTIONS.len()];
    let length = match kind {
        ColumnKind::Text => (room * fraction).min(SKELETON_TEXT_MAX),
        ColumnKind::Short => room * fraction * 0.7,
        ColumnKind::Number | ColumnKind::Age => (room * fraction * 0.5).min(SKELETON_NUMBER_MAX),
    };
    length.max(SKELETON_BAR_MIN).min(room.max(0.))
}

/// Marks for good every column where a cell among `rows` draws a dot; skips marked columns.
fn mark_toned(
    source: &dyn RowSource,
    columns: &[ColumnSpec],
    rows: Range<usize>,
    toned: &mut [bool],
) {
    let rows = rows.start..rows.end.min(source.len());
    for (col, (mark, spec)) in toned.iter_mut().zip(columns).enumerate() {
        if !*mark && spec.mark == ToneMark::Dot {
            *mark = rows.clone().any(|row| source.tone(row, col) != Tone::Plain);
        }
    }
}

fn sort_description(direction: SortDirection) -> &'static str {
    match direction {
        SortDirection::Ascending => SORTED_ASCENDING,
        SortDirection::Descending => SORTED_DESCENDING,
    }
}

/// A cell's text and its note as one line, for its tooltip and an accessibility client.
fn joined(text: &SharedString, note: &SharedString) -> SharedString {
    if note.is_empty() {
        text.clone()
    } else {
        format!("{text} {note}").into()
    }
}

/// Whether a column of `kind` draws its digits in tabular figures: every column of short
/// values (counts, ages, `2/3`), whose digits line up from row to row; not free text.
pub fn tabular(kind: ColumnKind) -> bool {
    kind != ColumnKind::Text
}

/// Digits of one width (OpenType `tnum`).
fn tabular_figures() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// A drag of a column's right edge: the table's entity and the column.
type EdgeDrag = (EntityId, usize);

pub struct LiveTable {
    /// The table's accessible name, e.g. `Jobs`.
    label: SharedString,
    state: Entity<TableState<Rows>>,
    /// The selected row's id; the Kit's table holds its position.
    selected: Option<SharedString>,
    _events: Subscription,
}

impl EventEmitter<LiveTableEvent> for LiveTable {}

impl LiveTable {
    /// `label` is the table's accessible name (`Jobs`); `rows` and `empty` as for
    /// [`LiveTable::set_rows`] and [`LiveTable::set_empty_state`].
    pub fn new(
        label: impl Into<SharedString>,
        columns: Vec<ColumnSpec>,
        rows: Rc<dyn RowSource>,
        empty: EmptyState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut delegate = Rows {
            hints: vec![None; columns.len()],
            toned: vec![false; columns.len()],
            columns,
            widths: Vec::new(),
            resized: HashMap::new(),
            fitted: None,
            drag: None,
            dragging: None,
            inset: 0.,
            source: rows,
            empty,
            view: cx.weak_entity(),
            scroll_x: VirtualListScrollHandle::new(),
            selected_row: None,
            walked: None,
            visible: 0..0,
            advance: Advance::default(),
            figures: tabular_figures(),
        };
        delegate.take_hints();
        let state = cx.new(|cx| {
            let mut state = TableState::new(delegate, window, cx)
                .loop_selection(false)
                .col_selectable(false)
                .col_movable(false)
                .col_resizable(false);
            state.delegate_mut().scroll_x = state.horizontal_scroll_handle.clone();
            state
        });
        let _events = cx.subscribe(&state, Self::on_table_event);
        Self {
            label: label.into(),
            state,
            selected: None,
            _events,
        }
    }

    /// The selected row's id.
    pub fn selected(&self) -> Option<&SharedString> {
        self.selected.as_ref()
    }

    /// Replace the rows (the next snapshot's) in O(1): the scroll stays and the selection moves to
    /// its row's new position (unselected without an event when gone). Hints are read here.
    pub fn set_rows(&mut self, rows: Rc<dyn RowSource>, cx: &mut Context<Self>) {
        let restore = restore_selection(self.selected.as_deref(), rows.as_ref());
        if restore == Restore::Gone {
            self.selected = None;
        }
        self.state.update(cx, |state, cx| {
            let delegate = state.delegate_mut();
            delegate.source = rows;
            delegate.take_hints();
            match restore {
                Restore::Nothing => {}
                Restore::Gone => state.clear_selection(cx),
                Restore::At(row) if state.selected_row() == Some(row) => {}
                Restore::At(row) => {
                    // Selecting a row scrolls it into view; new rows must not move the view, so
                    // put back whatever scroll was pending before.
                    let scroll = state.vertical_scroll_handle.0.clone();
                    let pending = scroll.borrow().deferred_scroll_to_item;
                    state.set_selected_row(row, cx);
                    scroll.borrow_mut().deferred_scroll_to_item = pending;
                }
            }
            cx.notify();
        });
    }

    /// Replace the columns (a new sort direction, a leading column). Columns with other titles
    /// start their hints and dot rooms afresh; widths a person set stay, by title.
    pub fn set_columns(&mut self, columns: Vec<ColumnSpec>, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let rows = state.delegate_mut();
            if !same_titles(&rows.columns, &columns) {
                rows.hints = vec![None; columns.len()];
                rows.toned = vec![false; columns.len()];
                rows.walked = None;
            }
            rows.columns = columns;
            rows.take_hints();
            rows.fitted = None;
            cx.notify();
        });
    }

    /// What the table shows while the source has no rows.
    pub fn set_empty_state(&mut self, empty: EmptyState, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            state.delegate_mut().empty = empty;
            cx.notify();
        });
    }

    /// Size column `column` as a drag of its right edge to `width` does, at the next frame (a
    /// restored view); `width` as the width functions count it, without the inset.
    pub fn resize_column(&mut self, column: usize, width: f32, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            state.delegate_mut().drag = Some((column, width));
            cx.notify();
        });
        cx.notify();
    }

    /// Select the row with this id and scroll it into view, without an event: the application
    /// chose it (a restored view, a link). `None` clears the selection.
    pub fn select(&mut self, id: Option<SharedString>, cx: &mut Context<Self>) {
        let source = self.state.read(cx).delegate().source.clone();
        let restore = restore_selection(id.as_deref(), source.as_ref());
        self.selected = match restore {
            Restore::At(_) => id,
            Restore::Nothing | Restore::Gone => None,
        };
        self.state.update(cx, |state, cx| match restore {
            Restore::At(row) => state.set_selected_row(row, cx),
            Restore::Nothing | Restore::Gone => state.clear_selection(cx),
        });
    }

    /// Scroll so that the row at this position is first in view, as far as the rows below allow.
    pub fn scroll_to_row(&mut self, row: usize, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            state
                .vertical_scroll_handle
                .scroll_to_item_strict(row, ScrollStrategy::Top);
            cx.notify();
        });
    }

    /// Give the table the keyboard focus (a page shown again): the keys of `# Keys` reach it.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        let handle = self.state.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
    }

    fn on_table_event(
        &mut self,
        state: Entity<TableState<Rows>>,
        event: &TableEvent,
        cx: &mut Context<Self>,
    ) {
        match event {
            TableEvent::SelectRow(row) => {
                let source = state.update(cx, |state, _| {
                    let rows = state.delegate_mut();
                    rows.walked = rows.walked.filter(|_| rows.selected_row == Some(*row));
                    rows.selected_row = Some(*row);
                    rows.source.clone()
                });
                if let Some(id) = newly_selected(self.selected.as_deref(), *row, source.as_ref()) {
                    self.selected = Some(id.clone());
                    cx.emit(LiveTableEvent::RowSelected { id });
                }
            }
            TableEvent::ClearSelection => {
                state.update(cx, |state, _| state.delegate_mut().selected_row = None);
                if self.selected.take().is_some() {
                    cx.emit(LiveTableEvent::SelectionCleared);
                }
            }
            TableEvent::DoubleClickedRow(row) => {
                let source = state.read(cx).delegate().source.clone();
                if let Some(id) = activated_row(*row, source.as_ref()) {
                    cx.emit(LiveTableEvent::RowActivated { id });
                }
            }
            _ => {}
        }
    }

    /// Enter activates the link walked to on the selected row, else the row; other keys go on.
    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self
            .selected
            .clone()
            .filter(|_| activates(&event.keystroke))
        {
            let rows = self.state.read(cx).delegate();
            let walked = in_view(rows.selected_row, &rows.visible).zip(rows.walked);
            let link = walked.and_then(|(row, col)| link_event(row, col, rows.source.as_ref()));
            cx.stop_propagation();
            cx.emit(link.unwrap_or(LiveTableEvent::RowActivated { id }));
        }
    }

    /// Right (`forward`) and Left walk the links of the selected row in view ([`walk_link`]);
    /// while the walk is on the row and goes nowhere, they go on to the Kit's table.
    fn walk(&mut self, forward: bool, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            let rows = state.delegate_mut();
            if let Some(row) = in_view(rows.selected_row, &rows.visible) {
                let links = (row, rows.columns.len());
                let to = walk_link(rows.source.as_ref(), links, rows.walked, forward);
                if to.is_some() || rows.walked.is_some() {
                    rows.walked = to;
                    cx.stop_propagation();
                    cx.notify();
                }
            }
        });
    }
}

impl Render for LiveTable {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.clone();
        let border = cx.theme().border;
        div()
            .id("live-table")
            .role(Role::Table)
            .aria_label(self.label.clone())
            .size_full()
            // Key events reach the table's own element first; Enter is not one of its keys.
            .on_key_down(cx.listener(Self::on_key_down))
            // Before the Kit's table moves between columns, Right and Left walk the row's links.
            .capture_action(cx.listener(|this, _: &SelectNextColumn, _, cx| this.walk(true, cx)))
            .capture_action(cx.listener(|this, _: &SelectPrevColumn, _, cx| this.walk(false, cx)))
            // Built once its width is known, so the frame that draws the table fits the columns to
            // it (a pass over the columns), never while an edge is dragged.
            .child(container_query(move |size, window, cx| {
                let available = f32::from(size.width) - 2. * TABLE_BORDER;
                if !cx.has_active_drag() {
                    state.update(cx, |state, cx| {
                        if state.delegate_mut().refit(available, window, cx) {
                            state.refresh(cx);
                        }
                    });
                }
                // The frame is square and drawn here: the Kit's rounded border does not clip the
                // header's fill. Rows and the header are `ROW_HEIGHT` rems tall.
                let row = rems(ROW_HEIGHT).to_pixels(window.rem_size());
                div().size_full().border_1().border_color(border).child(
                    DataTable::new(&state)
                        .bordered(false)
                        .with_size(Size::Size(row)),
                )
            }))
    }
}

/// The delegate the Kit's table reads: columns, widths, the current source and the empty state.
struct Rows {
    columns: Vec<ColumnSpec>,
    /// The content hint each column holds ([`settle_hint`]).
    hints: Vec<Option<usize>>,
    /// The widths drawn, from [`fit_widths`].
    widths: Vec<f32>,
    /// Widths a person set by dragging, by column title.
    resized: HashMap<SharedString, f32>,
    /// The table width the columns were fitted to; `None` once the columns or hints change.
    fitted: Option<f32>,
    /// A drag released since the last fit: the column and the width its edge left it at.
    drag: Option<(usize, f32)>,
    /// The edge being dragged: its column, and the column's left edge in the window.
    dragging: Option<(usize, f32)>,
    /// [`INSET`] in logical pixels at the window's rem size.
    inset: f32,
    source: Rc<dyn RowSource>,
    empty: EmptyState,
    view: WeakEntity<LiveTable>,
    /// The table's horizontal scroll, so that the skeleton follows the header sideways.
    scroll_x: VirtualListScrollHandle,
    /// The row the Kit's table shows selected, kept from its selection events.
    selected_row: Option<usize>,
    /// The column of the selected row's link that Right and Left walked to ([`walk_link`]).
    walked: Option<usize>,
    /// The rows in view, as the Kit's table last reported them.
    visible: Range<usize>,
    /// The columns where a visible cell has drawn a dot ([`mark_toned`]).
    toned: Vec<bool>,
    /// The room a character takes in the font in use, measured when that font changes.
    advance: Advance,
    /// Tabular figures, for the cells of the columns [`tabular`] names; built once, shared.
    figures: FontFeatures,
}

impl Rows {
    /// Takes the source's content hints ([`settle_hints`]); refits at the next frame when one
    /// changed. Marks the columns whose visible cells draw a dot.
    fn take_hints(&mut self) {
        if settle_hints(&mut self.hints, self.source.as_ref()) {
            self.fitted = None;
        }
        mark_toned(
            self.source.as_ref(),
            &self.columns,
            self.visible.clone(),
            &mut self.toned,
        );
    }

    /// Fits the columns to a table `available` wide after a drag, or when the width, font, rem
    /// size, columns or hints changed; whether the Kit's table must read the columns again.
    fn refit(&mut self, available: f32, window: &Window, cx: &App) -> bool {
        let inset = INSET * f32::from(window.rem_size());
        if self.advance.update(window, cx) || inset != self.inset {
            self.inset = inset;
            self.fitted = None;
        }
        let drag = self.drag.take();
        if drag.is_none() && self.fitted == Some(available) {
            return false;
        }
        let advance = self.advance.width;
        // The columns' room: the table's, less what the inset adds to its first and last.
        let room = available - 2. * self.extra();
        let fit =
            |rows: &Self| fit_widths(&rows.columns, &rows.hints, &rows.resized, room, advance);
        if let Some(drag) = drag {
            if self.widths.len() != self.columns.len() {
                self.widths = fit(self);
            }
            drag_edge(
                &self.columns,
                &self.widths,
                drag,
                advance,
                &mut self.resized,
            );
        }
        let widths = fit(self);
        self.fitted = Some(available);
        // After a drag the Kit holds the unrounded width of the dragged column.
        let changed = drag.is_some() || widths != self.widths;
        self.widths = widths;
        changed
    }

    fn request_sort(view: &WeakEntity<LiveTable>, column: usize, spec: &ColumnSpec, cx: &mut App) {
        let event = LiveTableEvent::SortRequested {
            column,
            direction: next_sort(spec.sort),
        };
        // The view is gone only while the window closes; nothing is left to tell.
        let _ = view.update(cx, |_, cx| cx.emit(event));
    }

    fn notice(icon: IconName, notice: &Notice) -> Empty {
        Empty::new().header(
            EmptyHeader::new()
                .media(
                    EmptyMedia::new()
                        .with_variant(EmptyMediaVariant::Icon)
                        .child(Icon::new(icon)),
                )
                .title(EmptyTitle::new().child(notice.title.clone()))
                .description(EmptyDescription::new().child(notice.detail.clone())),
        )
    }

    fn is_end(&self, col_ix: usize) -> bool {
        self.columns
            .get(col_ix)
            .is_some_and(|spec| align(spec.kind) == Align::End)
    }

    /// What the inset adds beyond the cell padding at the table's start and at its end.
    fn extra(&self) -> f32 {
        (self.inset - CELL_PADDING_X).max(0.)
    }

    /// What the inset adds to column `col` on its left (the first) and its right (the last).
    fn edges(&self, col: usize) -> (f32, f32) {
        let at = |edge: bool| if edge { self.extra() } else { 0. };
        (at(col == 0), at(col + 1 == self.columns.len()))
    }

    /// The line under a row, lighter than the frame and running between the insets.
    fn row_line(&self, cx: &App) -> Div {
        div()
            .absolute()
            .bottom_0()
            .left(px(self.inset))
            .right(px(self.inset))
            .border_b_1()
            .border_color(cx.theme().border.opacity(ROW_LINE))
    }

    /// The grip on column `col`'s right edge that drags it, a resize cursor over it, its cue shown
    /// on hover and while dragged. (The Kit's resize handles draw a divider between all titles.)
    fn edge_grip(&self, col: usize, cx: &mut Context<TableState<Self>>) -> Stateful<Div> {
        let table = cx.entity_id();
        let border = cx.theme().border;
        let dragged = self.dragging.is_some_and(|(dragged, _)| dragged == col);
        let group = SharedString::from(format!("live-table.edge.{col}"));
        let cue = div()
            .w(rems(EDGE_CUE))
            .h_full()
            .when(dragged, |cue| cue.bg(border))
            .group_hover(group.clone(), move |cue| cue.bg(border));
        div()
            .id(("live-table.edge", col))
            .group(group)
            .absolute()
            .top(px(-CELL_PADDING_Y))
            .bottom(px(-CELL_PADDING_Y))
            .right(px(-CELL_PADDING_X - self.edges(col).1))
            .w(rems(EDGE_GRIP))
            .flex()
            .justify_end()
            .cursor_col_resize()
            .child(cue)
            .on_click(|_, _, cx| cx.stop_propagation())
            .on_drag((table, col), |_, _, _, cx| cx.new(|_| EmptyView))
            .on_drag_move(
                cx.listener(move |state, event: &DragMoveEvent<EdgeDrag>, _, cx| {
                    if *event.drag(cx) == (table, col) {
                        let (pointer, edge) = (event.event.position.x, event.bounds.right());
                        let rows = state.delegate_mut();
                        rows.drag_to(col, f32::from(pointer), f32::from(edge));
                        state.refresh(cx);
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up(MouseButton::Left, cx.listener(Self::release))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::release))
    }

    /// Follows a drag of column `col`'s edge, drawn at `edge`, to `pointer` (a window x). Its left
    /// edge is taken at the start and holds, so the edge stays under the pointer.
    fn drag_to(&mut self, col: usize, pointer: f32, edge: f32) {
        let (Some(spec), Some(width)) = (self.columns.get(col), self.widths.get(col).copied())
        else {
            return;
        };
        let floor = title_width(spec, self.advance.width);
        let (left, right) = self.edges(col);
        let start = match self.dragging {
            Some((dragged, start)) if dragged == col => start,
            _ => edge - width - left - right,
        };
        self.dragging = Some((col, start));
        self.widths[col] = (pointer - start - left - right).max(floor);
    }

    /// Ends a drag of an edge ([`drag_edge`] at the next layout); the release goes no further, so
    /// the header under the pointer does not take it for a click that sorts.
    fn release(
        state: &mut TableState<Self>,
        _: &MouseUpEvent,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        let rows = state.delegate_mut();
        let Some((col, _)) = rows.dragging.take() else {
            return;
        };
        rows.drag = rows.widths.get(col).map(|width| (col, *width));
        cx.stop_propagation();
        // The view is gone only while the window closes; nothing is left to fit.
        let _ = rows.view.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    /// Skeleton rows on the fitted columns, under the real header, as tall as real rows.
    fn skeleton(&self, cx: &App) -> AnyElement {
        let offset = self.scroll_x.offset().x;
        v_flex()
            .id("live-table.loading")
            .role(Role::Status)
            .aria_label(LOADING_LABEL)
            .size_full()
            .overflow_hidden()
            .children((0..SKELETON_ROWS).map(|row| {
                h_flex()
                    .relative()
                    .flex_none()
                    .h(rems(ROW_HEIGHT))
                    .ml(offset)
                    .child(self.row_line(cx))
                    .children(
                        self.columns.iter().zip(&self.widths).enumerate().map(
                            |(col, (spec, width))| self.skeleton_cell(spec, *width, row, col, cx),
                        ),
                    )
            }))
            .into_any_element()
    }

    fn skeleton_cell(
        &self,
        spec: &ColumnSpec,
        width: f32,
        row: usize,
        col: usize,
        cx: &App,
    ) -> Div {
        let (left, right) = self.edges(col);
        let room = width - 2. * CELL_PADDING_X;
        h_flex()
            .flex_none()
            .w(px(width + left + right))
            .h_full()
            .pl(px(CELL_PADDING_X + left))
            .pr(px(CELL_PADDING_X + right))
            .when(self.is_end(col), |cell| cell.justify_end())
            .child(
                Skeleton::new()
                    .h(rems(SKELETON_BAR_HEIGHT))
                    .w(px(skeleton_bar(spec.kind, room, row, col)))
                    .rounded(cx.theme().radius),
            )
    }

    /// A link cell's text (`label`, in the link's or its tone's colour): the rest of the Kit's
    /// `Link` and the `Link` role of its link button. A press goes no further than the event.
    fn link(&self, label: Div, (row, col): (usize, usize), cx: &App) -> Stateful<Div> {
        let hover = cx.theme().link_hover;
        let (source, view) = (self.source.clone(), self.view.clone());
        label
            .id(("live-table.link", row * self.columns.len() + col))
            .role(Role::Link)
            .text_decoration_1()
            .text_decoration_color(cx.theme().link.opacity(LINK_LINE))
            .hover(move |link| link.text_color(hover))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(move |_, _, cx| {
                // The view is gone only while the window closes; nothing is left to tell.
                if let Some(event) = link_event(row, col, source.as_ref()) {
                    let _ = view.update(cx, |_, cx| cx.emit(event));
                }
            })
    }
}

impl TableDelegate for Rows {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        self.source.len()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        let Some(spec) = self.columns.get(col_ix) else {
            return Column::default();
        };
        // No `sort`: the header draws its own arrow, on the sorted column only. The first and
        // last columns carry the table's inset as padding.
        let width = self.widths.get(col_ix).copied().unwrap_or(TEXT_WIDTH);
        let (left, right) = self.edges(col_ix);
        Column::new(spec.title.clone(), spec.title.clone())
            .min_width(px(title_width(spec, self.advance.width) + left + right))
            .width(px(width + left + right))
            .movable(false)
            .selectable(false)
            .when(self.is_end(col_ix), Column::text_right)
            .paddings(Edges {
                top: px(CELL_PADDING_Y),
                bottom: px(CELL_PADDING_Y),
                left: px(CELL_PADDING_X + left),
                right: px(CELL_PADDING_X + right),
            })
    }

    fn render_th(
        &mut self,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(spec) = self.columns.get(col_ix).cloned() else {
            return div().id(("th", col_ix));
        };
        let view = self.view.clone();
        let grip = self.edge_grip(col_ix, cx);
        let end = self.is_end(col_ix);
        let theme = cx.theme();
        let (foreground, muted) = (theme.foreground, theme.muted_foreground);
        let arrow = spec.sort.map(|direction| {
            let icon = match direction {
                SortDirection::Ascending => IconName::ArrowUp,
                SortDirection::Descending => IconName::ArrowDown,
            };
            Icon::new(icon).xsmall().flex_none()
        });
        let title = div().min_w_0().truncate().child(spec.title.clone());
        let th = div()
            .id(("th", col_ix))
            .role(Role::ColumnHeader)
            .aria_label(spec.title.clone())
            .when_some(spec.sort, |th, direction| {
                th.aria_description(sort_description(direction))
            })
            .relative()
            .flex()
            .flex_1()
            .h_full()
            .min_w_0()
            .gap_1()
            .items_center()
            .cursor_pointer()
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(spec.sort.map_or(muted, |_| foreground))
            .hover(move |th| th.text_color(foreground))
            .when(end, |th| th.justify_end());
        // A right-aligned title keeps its right edge over the numbers: the arrow goes first.
        let th = if end {
            th.children(arrow).child(title)
        } else {
            th.child(title).children(arrow)
        };
        th.child(grip).on_click(move |_, _, cx| {
            cx.stop_propagation();
            Self::request_sort(&view, col_ix, &spec, cx);
        })
    }

    fn render_tr(
        &mut self,
        row_ix: usize,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> Stateful<Div> {
        // The Kit tints a selected row; a bar on its leading edge makes it findable at a glance.
        // The line under the row is the table's, between the insets, not the Kit's border.
        let accent = cx.theme().table_active_border;
        let tr = div()
            .id(("row", row_ix))
            .relative()
            .border_b_0()
            .child(self.row_line(cx))
            .when(self.selected_row == Some(row_ix), |tr| {
                tr.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .bottom_0()
                        .w(px(SELECTED_BAR))
                        .bg(accent),
                )
            });
        // An accessibility client reads a row as one line; build it only while one listens.
        if !window.is_a11y_active() || row_ix >= self.source.len() {
            return tr;
        }
        let source = &self.source;
        let cells: Vec<SharedString> = (0..self.columns.len())
            .map(|col| joined(&source.cell(row_ix, col), &source.note(row_ix, col)))
            .collect();
        let id = format!("{ROW_ACCESSIBILITY_PREFIX}{}", source.row_id(row_ix));
        tr.accessibility_id(id).aria_label(cells.join(", "))
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let text = self.source.cell(row_ix, col_ix);
        let note = self.source.note(row_ix, col_ix);
        let tone = self.source.tone(row_ix, col_ix);
        let (mark, quiet, figured) = self
            .columns
            .get(col_ix)
            .map_or((ToneMark::Dot, false, false), |spec| {
                (spec.mark, spec.quiet, tabular(spec.kind))
            });
        let marks = tone_marks(tone, mark, quiet);
        let theme = cx.theme();
        let dot = marks.dot.then_some(match tone {
            Tone::Plain | Tone::Muted => theme.muted_foreground,
            Tone::Success => theme.success,
            Tone::Warning => theme.warning,
            Tone::Danger => theme.danger,
        });
        let width = self.widths.get(col_ix).copied().unwrap_or(TEXT_WIDTH);
        let end = self.is_end(col_ix);
        // A dotless cell of a column with dots keeps the dot's room, so the text aligns.
        let slot = !marks.dot && !end && self.toned.get(col_ix).copied().unwrap_or(false);
        let chars = cell_chars(&text, &note);
        let cut = may_be_cut(chars, width, self.advance.width, marks.dot || slot);
        let link = !text.is_empty() && self.source.link(row_ix, col_ix);
        let label = div()
            .min_w_0()
            .truncate()
            .when(!note.is_empty(), |label| label.flex_none())
            .when(link, |label| label.text_color(theme.link))
            .map(|label| match marks.text {
                TextTone::Normal => label,
                TextTone::Muted => label.text_color(theme.muted_foreground),
                TextTone::Warn => label
                    .text_color(theme.warning)
                    .font_weight(FontWeight::MEDIUM),
                TextTone::Alarm => label
                    .text_color(theme.danger)
                    .font_weight(FontWeight::MEDIUM),
            })
            .child(text.clone());
        // A link sits in a slot that carries the focus ring while Right and Left walked to it.
        let label = if link {
            let at = (row_ix, col_ix);
            let walked = self.selected_row == Some(row_ix) && self.walked == Some(col_ix);
            h_flex()
                .min_w_0()
                .when(!note.is_empty(), |slot| slot.flex_none())
                .rounded(theme.radius)
                .child(self.link(label, at, cx).aria_label(text.clone()))
                .when(walked, |slot| slot.focus_ring_style(window, cx))
                .into_any_element()
        } else {
            label.into_any_element()
        };
        let cell = h_flex()
            .size_full()
            .min_w_0()
            .gap_1p5()
            .when(end, |cell| cell.justify_end())
            .when(figured, |cell| cell.font_features(self.figures.clone()))
            .when(slot, |cell| {
                cell.child(div().flex_none().size(px(TONE_DOT)))
            })
            .when_some(dot, |cell, color| {
                cell.child(
                    div()
                        .flex_none()
                        .size(px(TONE_DOT))
                        .rounded_full()
                        .bg(color),
                )
            })
            // A note gives way before the text it follows.
            .child(label)
            .when(!note.is_empty(), |cell| {
                cell.child(
                    div()
                        .min_w_0()
                        .relative()
                        .top(rems(NOTE_DROP))
                        .truncate()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(note.clone()),
                )
            });
        // Only a cell that may be cut becomes stateful: an id and a tooltip cost per cell.
        if cut {
            let whole = joined(&text, &note);
            cell.id(("live-table.cell", row_ix * self.columns.len() + col_ix))
                .tooltip(move |window, cx| Tooltip::new(whole.clone()).build(window, cx))
                .into_any_element()
        } else {
            cell.into_any_element()
        }
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let notice = match &self.empty {
            EmptyState::Arriving => return self.skeleton(cx),
            EmptyState::NoRows(notice) => Self::notice(IconName::Inbox, notice),
            EmptyState::NoMatch(notice) => Self::notice(IconName::Search, notice),
        };
        h_flex()
            .size_full()
            .justify_center()
            .child(notice.border_0())
            .into_any_element()
    }

    fn visible_rows_changed(
        &mut self,
        visible_range: Range<usize>,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) {
        mark_toned(
            self.source.as_ref(),
            &self.columns,
            visible_range.clone(),
            &mut self.toned,
        );
        self.visible = visible_range;
    }

    /// No strip after the last column: what the columns leave of the table's width is empty.
    fn render_last_empty_col(
        &mut self,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        div().flex_none()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::{
        Align, ColumnKind, ColumnSpec, LiveTableEvent, Restore, RowSource, SKELETON_BAR_MIN,
        SKELETON_NUMBER_MAX, SKELETON_TEXT_MAX, SortDirection, TextTone, Tone, ToneMark, ToneMarks,
        activated_row, activates, align, cell_chars, column_width, content_width, drag_edge,
        fit_widths, in_view, joined, link_event, mark_toned, may_be_cut, natural_width,
        newly_selected, next_sort, restore_selection, same_titles, settle_hint, settle_hints,
        skeleton_bar, tabular, text_minimum, title_width, tone_marks, walk_link,
    };
    use gpui_kit::{Keystroke, SharedString};

    /// Rows `0..len` whose id is `id-<n>`; `shift` moves every row down, as a row inserted
    /// above them would.
    struct Numbered {
        len: usize,
        shift: usize,
    }

    impl RowSource for Numbered {
        fn len(&self) -> usize {
            self.len
        }

        fn row_id(&self, row: usize) -> SharedString {
            format!("id-{}", row.wrapping_sub(self.shift)).into()
        }

        fn index_of(&self, id: &str) -> Option<usize> {
            let n: usize = id.strip_prefix("id-")?.parse().ok()?;
            let row = n + self.shift;
            (row < self.len).then_some(row)
        }

        fn cell(&self, row: usize, column: usize) -> SharedString {
            format!("{row}:{column}").into()
        }
    }

    /// Three rows of four columns whose columns 1 and 3 are links, except row 1's column 3,
    /// which has no text, and every cell of row 2.
    struct Linked;

    impl RowSource for Linked {
        fn len(&self) -> usize {
            3
        }

        fn row_id(&self, row: usize) -> SharedString {
            format!("id-{row}").into()
        }

        fn index_of(&self, _: &str) -> Option<usize> {
            None
        }

        fn cell(&self, row: usize, column: usize) -> SharedString {
            match (row, column) {
                (1, 3) => SharedString::default(),
                _ => format!("{row}:{column}").into(),
            }
        }

        fn link(&self, row: usize, column: usize) -> bool {
            row != 2 && column % 2 == 1
        }
    }

    /// Ten rows of three columns: column 1 has a warning dot on row 7, column 2 only muted
    /// cells (a muted dot each), column 0 no tone.
    struct Toned;

    impl RowSource for Toned {
        fn len(&self) -> usize {
            10
        }

        fn row_id(&self, row: usize) -> SharedString {
            row.to_string().into()
        }

        fn index_of(&self, _: &str) -> Option<usize> {
            None
        }

        fn cell(&self, _: usize, _: usize) -> SharedString {
            SharedString::default()
        }

        fn tone(&self, row: usize, column: usize) -> Tone {
            match (row, column) {
                (7, 1) => Tone::Warning,
                (_, 2) => Tone::Muted,
                _ => Tone::Plain,
            }
        }
    }

    /// `len` rows whose columns report these hints.
    struct Hinted {
        len: usize,
        chars: Vec<Option<usize>>,
    }

    impl RowSource for Hinted {
        fn len(&self) -> usize {
            self.len
        }

        fn row_id(&self, row: usize) -> SharedString {
            row.to_string().into()
        }

        fn index_of(&self, _: &str) -> Option<usize> {
            None
        }

        fn cell(&self, _: usize, _: usize) -> SharedString {
            SharedString::default()
        }

        fn column_chars(&self, column: usize) -> Option<usize> {
            self.chars.get(column).copied().flatten()
        }
    }

    /// The advance the expectations below are worked out with: 8 px per character.
    const ADVANCE: f32 = 8.;

    fn spec(title: &str, kind: ColumnKind, width: Option<f32>) -> ColumnSpec {
        ColumnSpec {
            title: SharedString::from(title.to_owned()),
            kind,
            sort: None,
            width,
            primary: false,
            quiet: false,
            mark: ToneMark::Dot,
        }
    }

    /// The same column, said to be the one read first.
    fn primary(spec: ColumnSpec) -> ColumnSpec {
        ColumnSpec {
            primary: true,
            ..spec
        }
    }

    /// Jobs of every workspace, described with widths and no hints: minimums 120, 280, 75, 170,
    /// 132, 88 (865 in all).
    fn jobs() -> Vec<ColumnSpec> {
        vec![
            spec("Workspace", ColumnKind::Text, None),
            spec("Name", ColumnKind::Text, Some(280.)),
            spec("Steps", ColumnKind::Short, None),
            spec("Status", ColumnKind::Short, Some(170.)),
            spec("Attempts", ColumnKind::Short, Some(132.)),
            spec("Age", ColumnKind::Age, None),
        ]
    }

    /// The same columns as an application with content hints describes them: no widths but the
    /// name's.
    fn hinted_jobs() -> Vec<ColumnSpec> {
        vec![
            spec("Workspace", ColumnKind::Text, None),
            spec("Name", ColumnKind::Text, Some(280.)),
            spec("Steps", ColumnKind::Short, None),
            spec("Status", ColumnKind::Short, None),
            spec("Attempts", ColumnKind::Short, None),
            spec("Age", ColumnKind::Age, None),
        ]
    }

    fn map(resized: &[(&str, f32)]) -> HashMap<SharedString, f32> {
        resized
            .iter()
            .map(|(title, width)| (SharedString::from(title.to_string()), *width))
            .collect()
    }

    fn fit(columns: &[ColumnSpec], resized: &[(&str, f32)], available: f32) -> Vec<f32> {
        fit_widths(columns, &[], &map(resized), available, ADVANCE)
    }

    fn fit_hinted(columns: &[ColumnSpec], content: &[Option<usize>], available: f32) -> Vec<f32> {
        fit_widths(columns, content, &HashMap::new(), available, ADVANCE)
    }

    /// Fits, drags `column`'s edge to `width` as the table does, and fits again.
    fn drag(
        columns: &[ColumnSpec],
        content: &[Option<usize>],
        available: f32,
        column: usize,
        width: f32,
    ) -> (Vec<f32>, Vec<f32>, HashMap<SharedString, f32>) {
        let mut resized = HashMap::new();
        let before = fit_widths(columns, content, &resized, available, ADVANCE);
        drag_edge(columns, &before, (column, width), ADVANCE, &mut resized);
        let after = fit_widths(columns, content, &resized, available, ADVANCE);
        (before, after, resized)
    }

    /// The x of the right edge of column `column`.
    fn edge(widths: &[f32], column: usize) -> f32 {
        widths.iter().take(column + 1).sum()
    }

    #[test]
    fn numbers_and_ages_are_flush_right_text_flush_left() {
        assert_eq!(align(ColumnKind::Text), Align::Start);
        assert_eq!(align(ColumnKind::Short), Align::Start);
        assert_eq!(align(ColumnKind::Number), Align::End);
        assert_eq!(align(ColumnKind::Age), Align::End);
    }

    #[test]
    fn short_values_counts_and_ages_draw_tabular_figures_and_free_text_does_not() {
        assert!(!tabular(ColumnKind::Text));
        assert!(tabular(ColumnKind::Short));
        assert!(tabular(ColumnKind::Number));
        assert!(tabular(ColumnKind::Age));
    }

    #[test]
    fn sort_cycles_unsorted_descending_ascending() {
        let mut direction = None;
        let mut seen = Vec::new();
        for _ in 0..4 {
            direction = next_sort(direction);
            seen.push(direction);
        }
        assert_eq!(
            seen,
            [
                Some(SortDirection::Descending),
                Some(SortDirection::Ascending),
                None,
                Some(SortDirection::Descending)
            ]
        );
    }

    #[test]
    fn selection_follows_its_id_to_the_new_position() {
        let moved = Numbered { len: 100, shift: 3 };
        assert_eq!(restore_selection(None, &moved), Restore::Nothing);
        assert_eq!(restore_selection(Some("id-10"), &moved), Restore::At(13));
        assert_eq!(restore_selection(Some("id-99"), &moved), Restore::Gone);
        assert_eq!(restore_selection(Some("other"), &moved), Restore::Gone);
    }

    #[test]
    fn a_selection_is_new_only_for_another_row_in_range() {
        let rows = Numbered { len: 5, shift: 0 };
        assert_eq!(newly_selected(None, 2, &rows), Some("id-2".into()));
        assert_eq!(newly_selected(Some("id-1"), 2, &rows), Some("id-2".into()));
        assert_eq!(newly_selected(Some("id-2"), 2, &rows), None);
        assert_eq!(newly_selected(None, 5, &rows), None);
    }

    #[test]
    fn enter_alone_activates_and_a_double_click_activates_a_row_in_range() {
        let key = |text: &'static str| activates(&Keystroke::parse(text).unwrap());
        assert!(key("enter"));
        assert!(!key("shift-enter"));
        assert!(!key("ctrl-enter"));
        assert!(!key("space"));
        assert!(!key("escape"));
        let rows = Numbered { len: 5, shift: 0 };
        assert_eq!(activated_row(4, &rows), Some("id-4".into()));
        assert_eq!(activated_row(5, &rows), None);
    }

    #[test]
    fn a_click_on_a_link_names_its_row_and_column_and_a_cell_without_text_is_no_link() {
        let link = |id: &str, column| {
            Some(LiveTableEvent::LinkActivated {
                id: id.into(),
                column,
            })
        };
        assert_eq!(link_event(0, 1, &Linked), link("id-0", 1));
        assert_eq!(link_event(1, 1, &Linked), link("id-1", 1));
        assert_eq!(link_event(0, 0, &Linked), None);
        assert_eq!(link_event(1, 3, &Linked), None);
        assert_eq!(link_event(2, 1, &Linked), None);
        assert_eq!(link_event(3, 1, &Linked), None);
    }

    #[test]
    fn keys_read_the_links_of_the_selected_row_only_while_it_is_in_view() {
        let view = 0..20;
        assert_eq!(in_view(Some(5), &view), Some(5));
        assert_eq!(
            in_view(Some(40), &view),
            None,
            "scrolled away: its source is not read"
        );
        assert_eq!(in_view(Some(20), &view), None);
        assert_eq!(in_view(None, &view), None);
    }

    #[test]
    fn right_and_left_walk_a_rows_links_and_left_from_the_first_goes_back_to_the_row() {
        let walk = |row, from, forward| walk_link(&Linked, (row, 4), from, forward);
        assert_eq!(walk(0, None, true), Some(1));
        assert_eq!(walk(0, Some(1), true), Some(3));
        assert_eq!(walk(0, Some(3), true), Some(3), "stays on the last link");
        assert_eq!(walk(0, Some(3), false), Some(1));
        assert_eq!(walk(0, Some(1), false), None, "back to the row");
        assert_eq!(walk(0, None, false), None);
        assert_eq!(
            walk(1, Some(1), true),
            Some(1),
            "a cell without text is skipped"
        );
        assert_eq!(walk(2, None, true), None, "a row without links");
        // New rows took the link the walk was on: Right goes back to the row, not past it.
        assert_eq!(walk(2, Some(3), true), None);
        assert_eq!(walk(2, Some(3), false), None);
    }

    #[test]
    fn a_source_reports_plain_cells_and_no_hints_unless_it_says_otherwise() {
        let rows = Numbered { len: 1, shift: 0 };
        assert_eq!(rows.tone(0, 0), Tone::Plain);
        assert_eq!(rows.column_chars(0), None);
        assert!(!rows.is_empty());
        assert_eq!(rows.cell(0, 1), SharedString::from("0:1"));
        assert_eq!(rows.note(0, 1), SharedString::default());
        assert!(!rows.link(0, 1));
    }

    #[test]
    fn a_new_sort_keeps_the_columns_a_new_title_does_not() {
        let column = |title: &'static str, sort| ColumnSpec {
            sort,
            ..spec(title, ColumnKind::Text, None)
        };
        let names = [column("Name", None), column("Age", None)];
        let sorted = [
            column("Name", Some(SortDirection::Ascending)),
            column("Age", None),
        ];
        assert!(same_titles(&names, &sorted));
        assert!(!same_titles(&names, &names[..1]));
        assert!(!same_titles(
            &names,
            &[column("Name", None), column("Owner", None)]
        ));
    }

    #[test]
    fn a_column_keeps_the_dot_room_once_a_visible_cell_drew_a_dot() {
        let columns = [
            spec("A", ColumnKind::Text, None),
            spec("B", ColumnKind::Short, None),
            spec("C", ColumnKind::Short, None),
        ];
        let mut toned = [false; 3];
        mark_toned(&Toned, &columns, 0..5, &mut toned);
        assert_eq!(toned, [false, false, true]);
        // Row 7 scrolls into view; a range past the end is clamped.
        mark_toned(&Toned, &columns, 5..40, &mut toned);
        assert_eq!(toned, [false, true, true]);
        // It scrolls away: the column keeps its room, so its text does not move.
        mark_toned(&Toned, &columns, 0..5, &mut toned);
        assert_eq!(toned, [false, true, true]);
        // A count column draws no dot and keeps no room for one.
        let mut counts = columns.clone();
        counts[1].mark = ToneMark::Text;
        let mut toned = [false; 3];
        mark_toned(&Toned, &counts, 0..10, &mut toned);
        assert_eq!(toned, [false, false, true]);
    }

    #[test]
    fn statuses_carry_a_dot_counts_colour_their_text_and_quiet_columns_are_muted() {
        let marks = |dot, text| ToneMarks { dot, text };
        let status = |tone| tone_marks(tone, ToneMark::Dot, false);
        assert_eq!(status(Tone::Plain), marks(false, TextTone::Normal));
        assert_eq!(status(Tone::Success), marks(true, TextTone::Normal));
        assert_eq!(status(Tone::Warning), marks(true, TextTone::Normal));
        assert_eq!(status(Tone::Danger), marks(true, TextTone::Alarm));
        assert_eq!(status(Tone::Muted), marks(true, TextTone::Muted));
        let count = |tone| tone_marks(tone, ToneMark::Text, false);
        assert_eq!(count(Tone::Plain), marks(false, TextTone::Normal));
        assert_eq!(count(Tone::Success), marks(false, TextTone::Normal));
        assert_eq!(count(Tone::Warning), marks(false, TextTone::Warn));
        assert_eq!(count(Tone::Danger), marks(false, TextTone::Alarm));
        assert_eq!(count(Tone::Muted), marks(false, TextTone::Muted));
        // A quiet column mutes its plain text; a tone still shows.
        let quiet = |tone, mark| tone_marks(tone, mark, true);
        assert_eq!(
            quiet(Tone::Plain, ToneMark::Dot),
            marks(false, TextTone::Muted)
        );
        assert_eq!(
            quiet(Tone::Danger, ToneMark::Dot),
            marks(true, TextTone::Alarm)
        );
        assert_eq!(
            quiet(Tone::Warning, ToneMark::Text),
            marks(false, TextTone::Warn)
        );
    }

    #[test]
    fn a_cell_may_be_cut_when_its_text_needs_more_than_the_room_left() {
        // 100 px: 84 inside the padding; at 8 px per character 12 characters need at least 78.
        assert!(!may_be_cut(12, 100., 8., false));
        assert!(may_be_cut(13, 100., 8., false));
        // A dot takes 12 px.
        assert!(may_be_cut(12, 100., 8., true));
        assert!(may_be_cut(1, 0., 8., false));
        // A wider font cuts the same text sooner.
        assert!(may_be_cut(12, 100., 9.6, false));
    }

    #[test]
    fn a_note_counts_with_its_space_in_the_width_and_reads_after_its_text() {
        // `12 (48s ago)`: twelve characters, as the whole cell's text counts them.
        assert_eq!(cell_chars("12", "(48s ago)"), 12);
        assert_eq!(cell_chars("0", ""), 1);
        // A count column of `14 (2m ago)` starts wide enough for its note: 11 characters.
        let restarts = spec("Restarts", ColumnKind::Short, None);
        let chars = cell_chars("14", "(2m ago)");
        assert_eq!(natural_width(&restarts, Some(chars), ADVANCE), 122.);
        assert!(!may_be_cut(chars, 122., ADVANCE, false));
        // Without the note's room the cell may be cut and shows it whole in a tooltip.
        assert!(may_be_cut(chars, content_width(2, ADVANCE), ADVANCE, false));
        assert_eq!(joined(&"14".into(), &"(2m ago)".into()), "14 (2m ago)");
        assert_eq!(joined(&"0".into(), &SharedString::default()), "0");
    }

    #[test]
    fn skeleton_bars_fit_their_cells_and_vary_by_row() {
        for row in 0..20 {
            for (col, kind) in [ColumnKind::Text, ColumnKind::Short, ColumnKind::Number]
                .into_iter()
                .enumerate()
            {
                let bar = skeleton_bar(kind, 200., row, col);
                assert!((SKELETON_BAR_MIN..=200.).contains(&bar), "{bar}");
            }
            assert!(skeleton_bar(ColumnKind::Age, 300., row, 4) <= SKELETON_NUMBER_MAX);
            assert!(skeleton_bar(ColumnKind::Text, 900., row, 0) <= SKELETON_TEXT_MAX);
        }
        let column: Vec<f32> = (0..7)
            .map(|row| skeleton_bar(ColumnKind::Text, 200., row, 0))
            .collect();
        assert!(column.windows(2).all(|pair| pair[0] != pair[1]));
        // A cell narrower than the shortest bar gets a bar as wide as the cell.
        assert_eq!(skeleton_bar(ColumnKind::Text, 10., 0, 0), 10.);
    }

    #[test]
    fn width_is_the_columns_or_the_kinds_and_never_narrower_than_the_title() {
        // A title's characters advance 7 px (the header's 0.875 of 8), and 40 px of chrome.
        assert_eq!(
            title_width(&spec("Name", ColumnKind::Text, None), ADVANCE),
            68.
        );
        let width = |title, kind, width| column_width(&spec(title, kind, width), ADVANCE);
        assert_eq!(width("Name", ColumnKind::Text, None), 120.);
        assert_eq!(width("Steps", ColumnKind::Short, None), 75.);
        assert_eq!(width("Status", ColumnKind::Short, Some(170.)), 170.);
        assert_eq!(width("Age", ColumnKind::Age, None), 88.);
        assert_eq!(width("Retry attempts", ColumnKind::Number, None), 138.);
        assert_eq!(width("Name", ColumnKind::Text, Some(320.)), 320.);
        assert_eq!(width("Steps", ColumnKind::Text, Some(10.)), 75.);
    }

    #[test]
    fn content_sets_the_natural_width_between_the_title_and_the_cap() {
        let natural = |spec: &ColumnSpec, chars| natural_width(spec, chars, ADVANCE);
        let steps = spec("Steps", ColumnKind::Short, None);
        // `2/3`: three characters, narrower than the title.
        assert_eq!(natural(&steps, Some(3)), title_width(&steps, ADVANCE));
        let status = spec("Status", ColumnKind::Short, None);
        // `Payment declined`: 16 characters and a dot.
        assert_eq!(natural(&status, Some(16)), content_width(16, ADVANCE));
        assert_eq!(content_width(16, ADVANCE), 162.);
        let name = spec("Name", ColumnKind::Text, None);
        assert_eq!(natural(&name, Some(120)), 360.);
        // The column's width stays a minimum; a hint replaces the kind's default.
        let wide = spec("Name", ColumnKind::Text, Some(280.));
        assert_eq!(natural(&wide, Some(20)), 280.);
        let workspace = spec("Workspace", ColumnKind::Text, None);
        assert_eq!(
            natural(&workspace, Some(7)),
            title_width(&workspace, ADVANCE)
        );
        assert_eq!(natural(&workspace, None), 120.);
    }

    #[test]
    fn widths_follow_the_advance_of_the_font_in_use() {
        // At a 14 px base size a narrow sans advances about 7.25 px, a monospace font 8.5 px.
        assert_eq!(content_width(20, 7.25), 179.);
        assert_eq!(content_width(20, 8.5), 204.);
        let name = spec("Name", ColumnKind::Text, None);
        assert_eq!(title_width(&name, 7.25), 66.);
        let columns = [name, spec("Age", ColumnKind::Age, None)];
        let hints = [Some(30), None];
        // In 400 px a name of 30 characters reads whole in either font.
        for advance in [7.25, 8.5] {
            let widths = fit_widths(&columns, &hints, &HashMap::new(), 400., advance);
            assert!(widths[0] >= content_width(30, advance), "{advance}");
            assert_eq!(widths[1], 88.);
        }
        // In 340 px it still does in the narrower font (252 + 88); in the wider one (289 + 88)
        // the same width cuts it, and the age stays whole.
        let narrow = fit_widths(&columns, &hints, &HashMap::new(), 340., 7.25);
        assert_eq!(narrow, [252., 88.]);
        assert!(narrow[0] >= content_width(30, 7.25));
        let wide = fit_widths(&columns, &hints, &HashMap::new(), 340., 8.5);
        assert_eq!(wide, [252., 88.]);
        assert!(wide[0] < content_width(30, 8.5));
    }

    #[test]
    fn columns_whose_minimums_fit_exactly_keep_them() {
        assert_eq!(fit(&jobs(), &[], 865.), [120., 280., 75., 170., 132., 88.]);
    }

    #[test]
    fn spare_width_goes_to_text_columns_by_their_minimums_and_ends_flush() {
        // 170 spare: 51 to Workspace, 119 to Name; short columns stay.
        let widths = fit(&jobs(), &[], 1035.6);
        assert_eq!(widths, [171., 399., 75., 170., 132., 88.]);
        assert_eq!(widths.iter().sum::<f32>(), 1035.);
    }

    #[test]
    fn a_table_narrower_than_the_minimums_cuts_its_text_columns_then_scrolls() {
        // Workspace gives 17 down to its title; Name keeps the 280 asked for; the rest stay.
        assert_eq!(fit(&jobs(), &[], 558.), [103., 280., 75., 170., 132., 88.]);
    }

    #[test]
    fn a_resized_column_keeps_its_width_and_the_others_adapt() {
        assert_eq!(
            fit(&jobs(), &[("Name", 200.)], 1035.),
            [370., 200., 75., 170., 132., 88.]
        );
        // No text column left to grow: every column the person left alone shares the spare.
        assert_eq!(
            fit(&jobs(), &[("Workspace", 150.), ("Name", 300.)], 1000.),
            [150., 300., 88., 201., 156., 105.]
        );
        let every = [("Name", 200.)];
        let one = [spec("Name", ColumnKind::Text, None)];
        assert_eq!(fit(&one, &every, 500.), [200.]);
    }

    #[test]
    fn a_single_column_fills_the_table_and_no_columns_fit_nothing() {
        assert_eq!(
            fit(&[spec("Name", ColumnKind::Text, None)], &[], 500.),
            [500.]
        );
        assert_eq!(
            fit(&[spec("Steps", ColumnKind::Short, None)], &[], 300.),
            [300.]
        );
        assert_eq!(
            fit(&[spec("Steps", ColumnKind::Short, None)], &[], 50.),
            [75.]
        );
        assert!(fit(&[], &[], 800.).is_empty());
    }

    #[test]
    fn short_columns_stay_narrow_and_text_cut_by_the_cap_gets_width_first() {
        // Workspace of 11 characters, Name of 60 (cut at 360), Steps `2/3`, Status of 16,
        // Attempts of 14, Age of 6.
        let content = [Some(11), Some(60), Some(3), Some(16), Some(14), Some(6)];
        let widths = fit_hinted(&hinted_jobs(), &content, 1100.);
        // Naturals 122, 360, 75, 162, 146, 82 (947): the 153 spare go to Name, the cut one.
        assert_eq!(widths, [122., 513., 75., 162., 146., 82.]);
        // Once Name reads whole (514), the rest goes to the text columns by their naturals.
        let widths = fit_hinted(&hinted_jobs(), &content, 1400.);
        // Name takes 154; the other 299 are shared 122:360 by Workspace and Name.
        assert_eq!(widths, [197., 738., 75., 162., 146., 82.]);
        assert_eq!(widths.iter().sum::<f32>(), 1400.);
    }

    #[test]
    fn hints_shared_by_several_cut_columns_follow_what_each_misses() {
        let columns = [
            spec("A", ColumnKind::Text, None),
            spec("B", ColumnKind::Text, None),
        ];
        // Each is cut at 360: A misses 74, B misses 234; 154 spare, half of what each misses.
        let widths = fit_hinted(&columns, &[Some(50), Some(70)], 874.);
        assert_eq!(widths, [397., 477.]);
    }

    #[test]
    fn text_columns_give_way_down_to_their_minimums_before_the_table_scrolls() {
        // Naturals 178, 360, 75, 170, 138, 74 (995).
        let content = [Some(18), Some(60), Some(3), Some(17), Some(13), Some(5)];
        let columns = hinted_jobs();
        // Workspace stops at its title, not at 72.
        assert_eq!(text_minimum(&columns[0], content[0], ADVANCE), 103.);
        assert_eq!(text_minimum(&columns[1], content[1], ADVANCE), 280.);
        // 95 px short: Name, the widest, gives first, down to the 280 asked for; Workspace
        // gives the last 15.
        let widths = fit_hinted(&columns, &content, 900.);
        assert_eq!(widths, [163., 280., 75., 170., 138., 74.]);
        assert_eq!(widths.iter().sum::<f32>(), 900.);
        // 295 px short: both at their minimums, the short columns whole; the table scrolls.
        let widths = fit_hinted(&columns, &content, 700.);
        assert_eq!(widths, [103., 280., 75., 170., 138., 74.]);
        // A column a person sized does not give way; the other one gives what it can, down to
        // its title, and the table scrolls the last 20 px.
        let widths = fit_widths(&columns, &content, &map(&[("Name", 360.)]), 900., ADVANCE);
        assert_eq!(widths, [103., 360., 75., 170., 138., 74.]);
    }

    #[test]
    fn the_primary_column_gives_way_only_after_the_other_text_columns() {
        let content = [Some(18), Some(60), Some(3), Some(17), Some(13), Some(5)];
        let mut columns = hinted_jobs();
        columns[1] = primary(columns[1].clone());
        // Room for every natural width: being primary changes nothing.
        let widths = fit_hinted(&columns, &content, 995.);
        assert_eq!(widths, [178., 360., 75., 170., 138., 74.]);
        // 75 px short: Workspace gives all of it although Name is wider.
        let widths = fit_hinted(&columns, &content, 920.);
        assert_eq!(widths, [103., 360., 75., 170., 138., 74.]);
        // 145 px short: Workspace stops at its title, Name gives the other 70.
        let widths = fit_hinted(&columns, &content, 850.);
        assert_eq!(widths, [103., 290., 75., 170., 138., 74.]);
    }

    #[test]
    fn spare_width_goes_to_the_primary_column_up_to_its_content_and_the_rest_stays_empty() {
        // Workspace of 11 characters, Name of 60 (cut at 360), Steps `2/3`, Status of 16,
        // Attempts of 14, Age of 6: naturals 122, 360, 75, 162, 146, 82 (947).
        let content = [Some(11), Some(60), Some(3), Some(16), Some(14), Some(6)];
        let mut columns = hinted_jobs();
        columns[1] = primary(columns[1].clone());
        // 153 spare: all of it to Name, which misses 154.
        let widths = fit_hinted(&columns, &content, 1100.);
        assert_eq!(widths, [122., 513., 75., 162., 146., 82.]);
        assert_eq!(widths.iter().sum::<f32>(), 1100.);
        // 453 spare: Name takes the 154 that make it whole (514), Workspace stays at its
        // content; the other 299 stay empty after Age.
        let widths = fit_hinted(&columns, &content, 1400.);
        assert_eq!(widths, [122., 514., 75., 162., 146., 82.]);
        assert_eq!(widths.iter().sum::<f32>(), 1101.);
    }

    #[test]
    fn after_the_primary_column_only_text_the_cap_cuts_takes_spare_width() {
        let columns = [
            primary(spec("A", ColumnKind::Text, None)),
            spec("B", ColumnKind::Text, None),
        ];
        // Both cut at 360: A misses 74, B 234. Of 154 spare A takes its 74 first, B the 80
        // left.
        assert_eq!(
            fit_hinted(&columns, &[Some(50), Some(70)], 874.),
            [434., 440.]
        );
        // With room for both, each reads whole and 172 px stay empty.
        assert_eq!(
            fit_hinted(&columns, &[Some(50), Some(70)], 1200.),
            [434., 594.]
        );
    }

    #[test]
    fn a_primary_column_without_a_hint_takes_all_the_spare_and_a_sized_one_none() {
        let columns = [
            primary(spec("Name", ColumnKind::Text, None)),
            spec("Age", ColumnKind::Age, None),
        ];
        assert_eq!(fit(&columns, &[], 500.), [412., 88.]);
        // Name sized by a person keeps its width, and no other column is stretched: the 212
        // px left stay empty.
        assert_eq!(fit(&columns, &[("Name", 200.)], 500.), [200., 88.]);
        let mut jobs = jobs();
        jobs[1] = primary(jobs[1].clone());
        assert_eq!(
            fit(&jobs, &[("Name", 200.)], 1035.),
            [120., 200., 75., 170., 132., 88.]
        );
    }

    #[test]
    fn dragging_the_last_column_wider_takes_the_empty_room_then_scrolls() {
        let content = [Some(11), Some(60), Some(3), Some(16), Some(14), Some(6)];
        let mut columns = hinted_jobs();
        columns[1] = primary(columns[1].clone());
        // 299 px are empty after Age at 1400 px; Age dragged to 200 takes 118 of them.
        let (before, after, _) = drag(&columns, &content, 1400., 5, 200.);
        assert_eq!(&after[..5], &before[..5]);
        assert_eq!(after.iter().sum::<f32>(), 1101. + 118.);
        // Dragged to 500 it passes the table's edge: the table scrolls 119 px sideways.
        let (_, after, _) = drag(&columns, &content, 1400., 5, 500.);
        assert_eq!(after.iter().sum::<f32>(), 1400. + 119.);
    }

    #[test]
    fn a_table_beside_a_detail_panel_shows_every_column() {
        // No widths. Workspace of 15 characters, Name of 10, Steps, Status of 16, Attempts of
        // 11, Age without a hint (88).
        let column = |title: &str, kind| spec(title, kind, None);
        let columns = [
            column("Workspace", ColumnKind::Text),
            column("Name", ColumnKind::Text),
            column("Steps", ColumnKind::Short),
            column("Status", ColumnKind::Short),
            column("Attempts", ColumnKind::Short),
            column("Age", ColumnKind::Age),
        ];
        let content = [Some(15), Some(10), Some(3), Some(16), Some(11), None];
        // Naturals 154, 114, 75, 162, 122, 88 (715) in 658 px: Workspace, the widest, gives 40
        // down to Name's 114, then the two give the last 17 together.
        let widths = fit_hinted(&columns, &content, 658.);
        assert_eq!(widths, [106., 105., 75., 162., 122., 88.]);
        assert_eq!(widths.iter().sum::<f32>(), 658.);
        // With Name the primary column, Workspace gives 51 down to its title and Name, whose
        // ten characters are fewer than the 24 a primary column keeps, gives nothing: the table
        // scrolls 6 px sideways.
        let mut named = columns.clone();
        named[1] = primary(named[1].clone());
        let widths = fit_hinted(&named, &content, 658.);
        assert_eq!(widths, [103., 114., 75., 162., 122., 88.]);
        // Narrower still, the text columns stop at their minimums (Workspace at its title, Name
        // at 72, or at its content when it is the primary column) and every title stays whole;
        // the table scrolls.
        for (columns, name) in [(&columns, 72.), (&named, 114.)] {
            let widths = fit_hinted(columns, &content, 560.);
            assert_eq!(widths, [103., name, 75., 162., 122., 88.]);
            for (spec, width) in columns.iter().zip(&widths) {
                assert!(*width >= title_width(spec, ADVANCE), "{}", spec.title);
            }
        }
    }

    /// The pods of a cluster as a Kubernetes client lists them, every column without a width:
    /// Name (the primary column), Namespace (quiet), Ready, Status, Restarts (a number) and Age.
    fn pods() -> [ColumnSpec; 6] {
        [
            primary(spec("Name", ColumnKind::Text, None)),
            ColumnSpec {
                quiet: true,
                ..spec("Namespace", ColumnKind::Text, None)
            },
            spec("Ready", ColumnKind::Short, None),
            spec("Status", ColumnKind::Short, None),
            spec("Restarts", ColumnKind::Number, None),
            spec("Age", ColumnKind::Age, None),
        ]
    }

    #[test]
    fn pods_beside_a_navigation_and_a_detail_column_keep_every_header_whole() {
        // A 1280 px window with a 256 px navigation column and a 380 px detail column leaves
        // the table 632 px, its frame included: 630 px, less the 9.5 px the inset (17.5 px at a
        // 14 px base size) adds beyond the cell padding on either side, for the columns.
        const AVAILABLE: f32 = 611.;
        let columns = pods();
        // Names of up to 48 characters, namespaces of up to 11 (`kube-system`), Ready `1/1`,
        // statuses of up to 9 (`Completed`) or 16 (`CrashLoopBackOff`); Restarts and Age give
        // no hint.
        let completed = [Some(48), Some(11), Some(3), Some(9), None, None];
        let crash_looping = [Some(48), Some(11), Some(3), Some(16), None, None];
        // The characters a width shows whole, as `content_width` counts them.
        let chars = |width: f32, advance: f32| {
            (0_usize..)
                .take_while(|n| content_width(n + 1, advance) <= width)
                .count()
        };
        // From 6.5 px per character (a narrow sans at 14 px) to 9.5 px (a monospace font at
        // 16 px), in quarter pixels.
        for advance in (0..=12).map(|step| 6.5 + 0.25 * step as f32) {
            for content in [&completed, &crash_looping] {
                let widths = fit_widths(&columns, content, &HashMap::new(), AVAILABLE, advance);
                for (spec, width) in columns.iter().zip(&widths) {
                    assert!(
                        *width >= title_width(spec, advance),
                        "{} at {advance}",
                        spec.title
                    );
                }
                // The primary column keeps 24 characters of its 48, and the columns never end
                // short of the table's edge.
                assert!(chars(widths[0], advance) >= 24, "{advance}");
                assert!(widths.iter().sum::<f32>() >= AVAILABLE, "{advance}");
            }
        }
        // At 6 px the columns fit exactly; at 6.5 px they need 17 px more than the room, at
        // 9.5 px more still, and the table scrolls sideways rather than cut a title or the name.
        let fits = fit_widths(&columns, &completed, &HashMap::new(), AVAILABLE, 6.);
        assert_eq!(fits.iter().sum::<f32>(), AVAILABLE);
        let narrow = fit_widths(&columns, &completed, &HashMap::new(), AVAILABLE, 6.5);
        assert_eq!(narrow.iter().sum::<f32>(), AVAILABLE + 17.);
        let scrolls = fit_widths(&columns, &completed, &HashMap::new(), AVAILABLE, 9.5);
        assert!(scrolls.iter().sum::<f32>() > AVAILABLE + 17.);
    }

    #[test]
    fn a_widened_column_keeps_its_left_edge_and_the_columns_to_its_right_give_way() {
        let (before, after, _) = drag(&jobs(), &[], 1035., 1, 450.);
        assert_eq!(before, [171., 399., 75., 170., 132., 88.]);
        // Workspace does not move, Name ends where the pointer let go.
        assert_eq!(after[0], before[0]);
        assert_eq!(edge(&after, 1), 171. + 450.);
        // The columns to the right were at their minimums: the table scrolls 51 px sideways.
        assert_eq!(&after[2..], &before[2..]);
        assert_eq!(after.iter().sum::<f32>(), 1035. + 51.);
    }

    #[test]
    fn freed_width_goes_to_the_columns_right_of_the_edge() {
        let (before, after, _) = drag(&jobs(), &[], 1035., 1, 300.);
        assert_eq!(after[0], before[0]);
        assert_eq!(edge(&after, 1), 171. + 300.);
        // 99 freed: no text column right of the edge, so all four share it by their minimums.
        assert_eq!(after, [171., 300., 90., 207., 160., 107.]);
        assert_eq!(after.iter().sum::<f32>(), 1035.);
    }

    #[test]
    fn a_middle_edge_moves_alone_and_text_to_its_right_is_restored_first() {
        // A workspace of 20 characters (194) and a name cut at 360 fill 1019 px exactly.
        let content = [Some(20), Some(60), Some(3), Some(16), Some(14), Some(6)];
        let (before, after, _) = drag(&hinted_jobs(), &content, 1019., 0, 150.);
        assert_eq!(before, [194., 360., 75., 162., 146., 82.]);
        // Narrowing Workspace to 150 gives the cut name the 44 px; the short columns stay.
        assert_eq!(after, [150., 404., 75., 162., 146., 82.]);
        let content = [Some(11), Some(60), Some(3), Some(16), Some(14), Some(6)];
        // Widen Steps: Workspace and Name stay; the others cannot give, the table scrolls.
        let (_, after, _) = drag(&hinted_jobs(), &content, 1100., 2, 120.);
        assert_eq!(&after[..2], [122., 513.]);
        assert_eq!(after[2], 120.);
        assert_eq!(&after[3..], [162., 146., 82.]);
        assert_eq!(after.iter().sum::<f32>(), 1145.);
    }

    #[test]
    fn the_last_edge_leaves_room_or_scrolls() {
        let (before, after, _) = drag(&jobs(), &[], 1035., 5, 70.);
        // Nothing to the right takes the freed width: the columns end short of the edge.
        assert_eq!(&after[..5], &before[..5]);
        assert_eq!(after[5], 70.);
        assert_eq!(after.iter().sum::<f32>(), 1035. - 18.);
        let (_, after, _) = drag(&jobs(), &[], 1035., 5, 140.);
        assert_eq!(after.iter().sum::<f32>(), 1035. + 52.);
    }

    #[test]
    fn a_drag_stops_at_the_title() {
        let (_, after, resized) = drag(&jobs(), &[], 1035., 3, 12.4);
        assert_eq!(after[3], title_width(&jobs()[3], ADVANCE));
        assert_eq!(resized.get("Status"), Some(&82.));
        let (_, after, _) = drag(&jobs(), &[], 1035., 3, 200.4);
        assert_eq!(after[3], 200.);
    }

    #[test]
    fn a_width_a_person_set_is_never_drawn_below_its_title() {
        let columns = hinted_jobs();
        let content = [Some(18), Some(60), Some(3), Some(17), Some(13), Some(5)];
        // At 700 px Workspace is at its 103 px title; a drag to the left leaves it there.
        let mut resized = HashMap::new();
        let drawn = fit_widths(&columns, &content, &resized, 700., ADVANCE);
        assert_eq!(drawn[0], 103.);
        drag_edge(&columns, &drawn, (0, 60.), ADVANCE, &mut resized);
        assert_eq!(resized.get("Workspace"), Some(&103.));
        // A wider font comes (10 px per character): the kept width grows to the wider title.
        let wider = fit_widths(&columns, &content, &resized, 700., 10.);
        assert_eq!(wider[0], title_width(&columns[0], 10.));
        assert_eq!(wider[0], 119.);
        // Dragging it to the right widens it from there.
        drag_edge(&columns, &drawn, (0, 140.), ADVANCE, &mut resized);
        assert_eq!(resized.get("Workspace"), Some(&140.));
    }

    #[test]
    fn widths_a_drag_set_survive_new_content_new_widths_and_new_columns() {
        let content = [Some(11), Some(60), Some(3), Some(16), Some(14), Some(6)];
        let (_, after, resized) = drag(&hinted_jobs(), &content, 1000., 1, 380.);
        assert_eq!(&after[..2], [122., 380.]);
        // Longer names arrive, the window grows: the dragged edge and the one left of it stay.
        let longer = [Some(30), Some(90), Some(3), Some(16), Some(14), Some(6)];
        let wider = fit_widths(&hinted_jobs(), &longer, &resized, 1400., ADVANCE);
        assert_eq!(&wider[..2], [122., 380.]);
        assert_eq!(wider.iter().sum::<f32>(), 1400.);
        // The Workspace column goes away (one workspace): Name keeps its width by title.
        let one_workspace = &hinted_jobs()[1..];
        let fitted = fit_widths(one_workspace, &longer[1..], &resized, 900., ADVANCE);
        assert_eq!(fitted[0], 380.);
    }

    #[test]
    fn a_second_drag_keeps_the_first() {
        let mut resized = HashMap::new();
        let columns = jobs();
        let first = fit_widths(&columns, &[], &resized, 1035., ADVANCE);
        drag_edge(&columns, &first, (3, 200.), ADVANCE, &mut resized);
        let second = fit_widths(&columns, &[], &resized, 1035., ADVANCE);
        drag_edge(&columns, &second, (1, 350.), ADVANCE, &mut resized);
        let third = fit_widths(&columns, &[], &resized, 1035., ADVANCE);
        assert_eq!(third[0], second[0]);
        assert_eq!(third[1], 350.);
        // Status keeps the width its own drag gave it; Attempts and Age take the rest.
        assert_eq!(third[3], 200.);
        assert_eq!(third.iter().sum::<f32>(), 1035.);
    }

    #[test]
    fn a_drag_of_a_column_that_is_not_there_changes_nothing() {
        let mut resized = HashMap::new();
        drag_edge(&jobs(), &[1.; 6], (9, 100.), ADVANCE, &mut resized);
        assert!(resized.is_empty());
    }

    #[test]
    fn a_hint_grows_at_once_and_shrinks_only_by_a_clear_margin() {
        assert_eq!(settle_hint(None, Some(12)), Some(12));
        assert_eq!(settle_hint(Some(12), Some(13)), Some(13));
        // Four characters is the least margin, a quarter of the hint above sixteen.
        assert_eq!(settle_hint(Some(12), Some(9)), Some(12));
        assert_eq!(settle_hint(Some(12), Some(8)), Some(8));
        assert_eq!(settle_hint(Some(60), Some(46)), Some(60));
        assert_eq!(settle_hint(Some(60), Some(45)), Some(45));
        // A source that says nothing leaves the hint as it was.
        assert_eq!(settle_hint(Some(12), None), Some(12));
        assert_eq!(settle_hint(None, None), None);
    }

    #[test]
    fn live_hints_move_the_columns_only_when_text_no_longer_fits_or_clearly_shrank() {
        let mut held = vec![None; 3];
        let snapshot = |len, chars: [Option<usize>; 3]| Hinted {
            len,
            chars: chars.to_vec(),
        };
        assert!(settle_hints(
            &mut held,
            &snapshot(40, [Some(11), Some(52), Some(3)])
        ));
        assert_eq!(held, [Some(11), Some(52), Some(3)]);
        // The longest names go, the workspace shortens by one: nothing moves. A longer name
        // comes: its column grows at once.
        assert!(!settle_hints(
            &mut held,
            &snapshot(40, [Some(10), Some(49), Some(3)])
        ));
        assert!(settle_hints(
            &mut held,
            &snapshot(40, [Some(10), Some(53), Some(3)])
        ));
        assert_eq!(held, [Some(11), Some(53), Some(3)]);
        // A filter that matches nothing says nothing about the columns.
        assert!(!settle_hints(
            &mut held,
            &snapshot(0, [Some(0), Some(0), Some(0)])
        ));
        assert_eq!(held, [Some(11), Some(53), Some(3)]);
        // A filter that leaves only short names narrows the column once.
        assert!(settle_hints(
            &mut held,
            &snapshot(3, [Some(11), Some(20), Some(3)])
        ));
        assert_eq!(held, [Some(11), Some(20), Some(3)]);
    }
}
