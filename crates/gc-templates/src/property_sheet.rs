//! Property sheet: what one object has, in titled sections on a scrollable sheet — label/value
//! rows, chips that copy themselves, key-over-value entries with long values clamped, links,
//! plain lines, and small tables with a tone per cell. One column of sections while the sheet is
//! at most `WIDE_AT` pixels wide, two columns above that.
//!
//! [`PropertySheet`] is plain data in, events out: the application gives [`Section`]s of strings,
//! [`Tone`]s and flags, already summarised off the UI thread, and hears
//! [`PropertySheetEvent::LinkActivated`] with the section and index of a link that was pressed,
//! and [`PropertySheetEvent::Copied`] after a value went to the clipboard. The sheet knows nothing
//! of what the object is: whether a link opens is its [`LinkItem::openable`] or [`Row::link`], how
//! a cell or a row reads is its [`Cell::tone`] or [`Row::tone`]. Times and ages arrive formatted;
//! the application refreshes them by setting the sections again ([`PropertySheet::set_sections`]
//! skips equal ones).
//!
//! Previews of long chips and entries, the table's column shares and the split into columns are
//! worked out once, when the sections are set, not per frame: a frame lays out at most
//! `CHIP_CHARS` characters of a collapsed chip and `CLAMP_CHARS` of a collapsed entry.
//!
//! A [`Body::Rows`] longer than `WINDOW_FROM` rows (a pod's thousand containers) is drawn whole
//! once, which measures where each row sits. Later frames reserve the body's measured height and
//! lay out, while they prepaint, only the rows the clip shows at that moment, each where it was
//! measured, as GPUI's `list` does. So the sheet looks and scrolls the same, a jump of any length
//! (dragging the scrollbar) included, while a frame lays out about one viewport of rows. A body
//! that changes, or a window whose width or rem size changes, or a sheet that changes between
//! one and two columns, draws the body whole again. When the body's width changes otherwise,
//! or a row lays out at another height than measured, that frame measures every row again in
//! place: the rows in view are right, and what follows the body moves to its new height on the
//! next frame.
//!
//! # Use
//!
//! ```ignore
//! let sheet = cx.new(|cx| PropertySheet::new(vec![
//!     Section {
//!         title: "Details".into(),
//!         count: false,
//!         body: Body::Rows(vec![Row {
//!             label: "Created".into(),
//!             value: "2 days ago".into(),
//!             secondary: "2026-11-24 09:12".into(),
//!             ..Row::default()
//!         }]),
//!     },
//!     Section { title: "Tags".into(), count: true, body: Body::Chips(tags) },
//! ], cx));
//! cx.subscribe(&sheet, |this, _, event: &PropertySheetEvent, cx| match event {
//!     PropertySheetEvent::LinkActivated { section, index } => this.open(*section, *index, cx),
//!     PropertySheetEvent::Copied { label, .. } => this.say(format!("Copied {label}"), cx),
//! })
//! .detach();
//! // In render, inside a parent with a definite size (a page body, a tab):
//! div().size_full().child(sheet.clone())
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up.
//!
//! # Adapt
//!
//! - A section is a Kit `GroupBox` on the theme's `group_box` surface with a hairline, its heading
//!   and optional count above it. The heading is semibold in the text colour and its count a
//!   muted caption, so a heading never reads as one of the muted labels under it, nor a label as
//!   a value. A section is drawn as given, even empty: leave out what the object does not have.
//! - [`Body::Rows`] is a Kit `DescriptionList`, labels in a column `LABEL_WIDTH` rems wide. The
//!   value sits beside its label, the secondary text and the copy button right after the value,
//!   never at the far edge of the sheet; [`Row::below`] is a quiet line under them. A toned row is
//!   a dot and its word, as a table cell; a [`Row::link`] value is a link, as in [`Body::Links`].
//!   Values, links included, wrap at the width they are given, a long word too; nothing is cut.
//! - [`Body::Chips`] are Kit `Tag`s in the mono font; a chip longer than `CHIP_CHARS` characters
//!   shows its start until Show more shows them all whole. An entry of [`Body::Entries`] longer
//!   than `CLAMP_LINES` lines or `CLAMP_CHARS` characters is clamped until its own Show more.
//! - [`Body::Links`]: a link that cannot be opened is plain text; the mark is an outlined `Tag`.
//!   A link is drawn here, in the theme's `link` colour and underlined, so that it wraps and
//!   takes the focus; the Kit's `Link` does neither.
//! - [`Body::Table`]: a column's share of the width follows its longest text ([`column_widths`]);
//!   a longer header or cell wraps inside its column. A toned cell is a dot and its word; the
//!   word keeps the body colour except for [`Tone::Critical`] (danger) and [`Tone::Muted`]
//!   (muted).
//! - `WIDE_AT`: where the sheet goes to two columns. [`left_column_len`] keeps the order of the
//!   sections and balances the columns by [`section_weight`].
//! - `WINDOW_FROM`: the longest Rows body drawn whole on every frame.
//! - The copy (`SHOW_MORE`, `SHOW_LESS`, `COPY`, `LABEL`) is in constants.
//!
//! # Keys
//!
//! Copy buttons and Show more are Kit buttons, and chips and links take the focus too: Tab moves
//! through them, Enter or Space presses them (a chip copies itself, a link opens). Show more and
//! Show less say what they open or close in their accessible name and whether it is open in
//! their expanded state. The copy buttons and links of a long Rows body's rows outside its
//! window are not drawn, so Tab moves past them.

use std::cell::RefCell;
use std::collections::HashSet;
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::clipboard::Clipboard;
use gpui_kit::component::description_list::{DescriptionItem, DescriptionList};
use gpui_kit::component::group_box::{GroupBox, GroupBoxVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, ElementExt as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, ClipboardItem, Context, Div, EventEmitter,
    FocusHandle, FontWeight, Hsla, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Pixels, Render, Role, SharedString, StatefulInteractiveElement as _,
    StyleRefinement, Styled as _, WeakEntity, Window, canvas, div, point, px, relative, rems, size,
};

/// Above this width, in pixels, the sheet puts its sections in two columns.
const WIDE_AT: f32 = 880.;
/// Width of the label column of label/value rows and labelled links, in rems.
const LABEL_WIDTH: f32 = 9.;
/// Diameter of a tone's dot, in rems.
const DOT: f32 = 0.5;
/// The line box of a table's cells, in rems: a toned cell's dot is centred on its first line.
const CELL_LINE: f32 = 1.5;
/// The opacity of a link's underline at rest; under the pointer it is the link's colour.
const LINK_LINE: f32 = 0.5;
/// A chip longer than this many characters shows its start until Show more: about what a chip
/// holds in the mono font before it crowds its line.
const CHIP_CHARS: usize = 56;
/// An entry's value longer than this many characters, or than `CLAMP_LINES` lines, is clamped.
const CLAMP_CHARS: usize = 240;
const CLAMP_LINES: usize = 3;
/// A table column's share counts at least and at most this many characters.
const COLUMN_MIN_CHARS: usize = 4;
const COLUMN_MAX_CHARS: usize = 40;
/// Characters a toned cell's dot and its gap count as.
const DOT_CHARS: usize = 2;
/// Chips counted per line, and lines a section's heading and padding count as, when sections
/// are weighed for the column split.
const CHIPS_PER_LINE: usize = 3;
const HEADING_LINES: usize = 2;
const SHOW_MORE: &str = "Show more";
const SHOW_LESS: &str = "Show less";
/// The copy buttons' label, before what they copy.
const COPY: &str = "Copy";
/// The sheet's accessible name.
const LABEL: &str = "Properties";

/// One titled section of the sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub title: SharedString,
    /// Show the number of entries beside the title.
    pub count: bool,
    pub body: Body,
}

/// What a section holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    /// Label/value rows.
    Rows(Vec<Row>),
    /// Chips; pressing one copies its text.
    Chips(Vec<SharedString>),
    /// Keys, each over its value.
    Entries(Vec<Entry>),
    Links(Vec<LinkItem>),
    /// One text per line.
    Lines {
        lines: Vec<SharedString>,
        /// Draw the lines in the theme's mono font.
        mono: bool,
        /// Each line has a copy button.
        copyable: bool,
    },
    Table(Table),
}

/// One label/value row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub label: SharedString,
    pub value: SharedString,
    /// Muted text after the value, e.g. the moment beside a relative time; empty shows none.
    pub secondary: SharedString,
    /// Draw the value in the theme's mono font (identifiers, digests).
    pub mono: bool,
    /// The value has a copy button.
    pub copyable: bool,
    /// `Some`: a dot before the value, see [`Tone`]; a link shows none.
    pub tone: Option<Tone>,
    /// The value opens something: a link that emits [`PropertySheetEvent::LinkActivated`] with
    /// the row's index. An empty value is never a link.
    pub link: bool,
    /// A quiet line under the value, e.g. further values of what the row names (`Ports 80`);
    /// empty shows none.
    pub below: SharedString,
}

/// One key over its value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub key: SharedString,
    pub value: SharedString,
    /// Draw the value in the theme's mono font.
    pub mono: bool,
    /// The value has a copy button, beside the key.
    pub copyable: bool,
}

/// One link.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinkItem {
    /// Shown in the label column; when every link of a section has none, there is no column.
    pub label: SharedString,
    pub text: SharedString,
    /// A short mark after the link, e.g. `primary`.
    pub mark: Option<SharedString>,
    /// The link can be opened: it emits [`PropertySheetEvent::LinkActivated`]. Otherwise it is
    /// plain text.
    pub openable: bool,
}

/// A small table: a head row and rows of cells.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub headers: Vec<SharedString>,
    pub rows: Vec<TableRow>,
}

/// One row of a [`Table`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableRow {
    pub cells: Vec<Cell>,
    /// A line under the row, muted and wrapping; empty shows none.
    pub message: SharedString,
}

/// One cell of a [`TableRow`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cell {
    pub text: SharedString,
    /// `Some`: a dot before the text, see [`Tone`].
    pub tone: Option<Tone>,
}

/// How a cell's state reads: the colour of its dot, and of its text for `Critical` and `Muted`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Neutral,
    Positive,
    Warning,
    Critical,
    Muted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PropertySheetEvent {
    /// The openable link at `index` of the [`Body::Links`], or the linked row at `index` of the
    /// [`Body::Rows`], of section `section` was pressed.
    LinkActivated { section: usize, index: usize },
    /// `value` went to the clipboard: `label` is the row's label or the entry's key, or the
    /// section's title for a chip or a line.
    Copied {
        label: SharedString,
        value: SharedString,
    },
}

/// The start of `value` a collapsed entry shows, or `None` when the whole value fits: at most
/// `CLAMP_CHARS` characters and `CLAMP_LINES` lines. Looks at no more than that much of it.
pub fn preview(value: &str) -> Option<SharedString> {
    let mut lines = 1;
    for (chars, (index, character)) in value.char_indices().enumerate() {
        if character == '\n' {
            lines += 1;
        }
        if chars == CLAMP_CHARS || lines > CLAMP_LINES {
            return Some(format!("{}…", value[..index].trim_end()).into());
        }
    }
    None
}

/// The start of `text` a collapsed chip shows, or `None` when it has at most `CHIP_CHARS`
/// characters. Looks at no more than that much of it.
pub fn chip_preview(text: &str) -> Option<SharedString> {
    let (cut, _) = text.char_indices().nth(CHIP_CHARS)?;
    Some(format!("{}…", &text[..cut]).into())
}

/// Each column's share of a table's width, summing to one: its longest text (the header, or a
/// cell with its dot), between `COLUMN_MIN_CHARS` and `COLUMN_MAX_CHARS` characters. A row with
/// more cells than headers adds columns.
pub fn column_widths(table: &Table) -> Vec<f32> {
    let columns = table
        .rows
        .iter()
        .map(|row| row.cells.len())
        .fold(table.headers.len(), usize::max);
    let mut chars = vec![0; columns];
    for (width, header) in chars.iter_mut().zip(&table.headers) {
        *width = header.chars().count();
    }
    for row in &table.rows {
        for (width, cell) in chars.iter_mut().zip(&row.cells) {
            let dot = if cell.tone.is_some() { DOT_CHARS } else { 0 };
            *width = (*width).max(cell.text.chars().count() + dot);
        }
    }
    let chars: Vec<usize> = chars
        .into_iter()
        .map(|width| width.clamp(COLUMN_MIN_CHARS, COLUMN_MAX_CHARS))
        .collect();
    let total: usize = chars.iter().sum();
    chars
        .into_iter()
        .map(|width| width as f32 / total as f32)
        .collect()
}

/// About how many lines `section` takes collapsed, its heading included.
pub fn section_weight(section: &Section) -> usize {
    HEADING_LINES
        + match &section.body {
            Body::Rows(rows) => rows
                .iter()
                .map(|row| 1 + usize::from(!row.below.is_empty()))
                .sum(),
            Body::Chips(chips) => chips.len().div_ceil(CHIPS_PER_LINE),
            Body::Entries(entries) => entries.iter().map(entry_lines).sum(),
            Body::Links(links) => links.len(),
            Body::Lines { lines, .. } => lines.len(),
            Body::Table(table) => {
                let rows = table.rows.iter();
                1 + rows
                    .map(|row| 1 + usize::from(!row.message.is_empty()))
                    .sum::<usize>()
            }
        }
}

/// Lines a collapsed entry takes: its key, at most `CLAMP_LINES` of its value, and Show more
/// when it is clamped.
fn entry_lines(entry: &Entry) -> usize {
    let lines = entry.value.lines().take(CLAMP_LINES + 1).count().max(1);
    let clamped = lines > CLAMP_LINES || entry.value.len() > CLAMP_CHARS;
    1 + lines.min(CLAMP_LINES) + usize::from(clamped)
}

/// How many of the sections, weighed by [`section_weight`], go in the left column, in order, so
/// that the taller column is as short as it can be. All of them when there are fewer than two.
pub fn left_column_len(weights: &[usize]) -> usize {
    let total: usize = weights.iter().sum();
    let mut best = (usize::MAX, weights.len());
    let mut left = 0;
    for (index, weight) in weights
        .iter()
        .enumerate()
        .take(weights.len().saturating_sub(1))
    {
        left += weight;
        let taller = left.max(total - left);
        if taller < best.0 {
            best = (taller, index + 1);
        }
    }
    best.1
}

/// The number a section's heading shows: its rows, chips, entries, links, lines or table rows.
fn entry_count(body: &Body) -> usize {
    match body {
        Body::Rows(rows) => rows.len(),
        Body::Chips(chips) => chips.len(),
        Body::Entries(entries) => entries.len(),
        Body::Links(links) => links.len(),
        Body::Lines { lines, .. } => lines.len(),
        Body::Table(table) => table.rows.len(),
    }
}

/// A sheet this wide, in pixels, shows two columns of sections.
fn is_wide(width: f32) -> bool {
    width > WIDE_AT
}

/// The colours of a tone's dot and of its word.
fn tone_colors(tone: Tone, cx: &App) -> (Hsla, Hsla) {
    let theme = cx.theme();
    match tone {
        Tone::Neutral => (theme.foreground, theme.foreground),
        Tone::Positive => (theme.success, theme.foreground),
        Tone::Warning => (theme.warning, theme.foreground),
        Tone::Critical => (theme.danger, theme.danger),
        Tone::Muted => (theme.muted_foreground, theme.muted_foreground),
    }
}

/// What the sheet works out for a section when the sections are set.
struct Prepared {
    /// Per chip or entry: its preview when it is long.
    previews: Vec<Option<SharedString>>,
    /// Per chip: its focus handle, so the keyboard reaches it.
    focus: Vec<FocusHandle>,
    /// Per table column: its share of the width.
    widths: Vec<f32>,
}

/// Works out `section`'s previews and column shares, reusing `focus` for its chips.
fn prepare(section: &Section, mut focus: Vec<FocusHandle>, cx: &mut App) -> Prepared {
    let (previews, widths) = match &section.body {
        Body::Chips(chips) => (
            chips.iter().map(|chip| chip_preview(chip)).collect(),
            vec![],
        ),
        Body::Entries(entries) => (entries.iter().map(|e| preview(&e.value)).collect(), vec![]),
        Body::Table(table) => (vec![], column_widths(table)),
        _ => (vec![], vec![]),
    };
    let chips = match &section.body {
        Body::Chips(chips) => chips.len(),
        _ => 0,
    };
    focus.truncate(chips);
    while focus.len() < chips {
        focus.push(cx.focus_handle().tab_stop(true));
    }
    Prepared {
        previews,
        focus,
        widths,
    }
}

/// A Rows body longer than this many rows is drawn in a window once it has been measured.
const WINDOW_FROM: usize = 64;
/// How far, in pixels, a row's height may differ from its measure and still count as the same.
const SAME_PLACE: f32 = 0.01;

/// What a frame needs to lay out the rows of a long Rows body: where each one sits.
struct RowsWindow {
    /// Per row: its top and its bottom below the body's top, as measured.
    tops: Vec<f32>,
    ends: Vec<f32>,
    /// Every row has been measured since the body, or what its measure holds for, changed.
    measured: bool,
    /// The body's width when measured.
    width: f32,
    /// The window's width, the rem size, and whether the sheet was wide, when last drawn.
    key: (f32, f32, bool),
    /// Per row while the body is drawn whole: the window's y of its label's top, and the taller
    /// of its label and its value.
    frame: Vec<(f32, f32)>,
}

impl RowsWindow {
    fn new(rows: usize) -> Self {
        Self {
            tops: vec![0.; rows],
            ends: vec![0.; rows],
            measured: false,
            width: 0.,
            key: (0., 0., false),
            frame: vec![(0., 0.); rows],
        }
    }

    /// The space between two rows, as measured.
    fn gap(&self) -> f32 {
        match (self.tops.get(1), self.ends.first()) {
            (Some(second), Some(first_end)) => second - first_end,
            _ => 0.,
        }
    }
}

/// Per section: the window of a body that is Rows longer than `WINDOW_FROM` rows.
#[derive(Default)]
struct Layout {
    windows: Vec<Option<RowsWindow>>,
}

/// The rows that reach into `from..to`, offsets below the first row's top, given each row's top
/// and bottom there.
fn rows_in(tops: &[f32], ends: &[f32], from: f32, to: f32) -> Range<usize> {
    let first = ends.partition_point(|end| *end <= from);
    let last = tops.partition_point(|top| *top < to);
    first..last.max(first)
}

/// Each row's top and bottom when rows of `heights` are stacked `gap` apart from 0.
fn stack(heights: &[f32], gap: f32) -> (Vec<f32>, Vec<f32>) {
    let mut top = 0.;
    heights
        .iter()
        .map(|height| {
            let place = (top, top + height);
            top += height + gap;
            place
        })
        .unzip()
}

/// The sheet. See the module documentation.
pub struct PropertySheet {
    sections: Vec<Section>,
    /// Per section, what was worked out when it was set.
    prepared: Vec<Prepared>,
    /// Sections in the left column while the sheet is wide.
    left: usize,
    /// Sections whose chips are shown whole.
    chips_open: HashSet<usize>,
    /// Entries shown whole: their section and key.
    entries_open: HashSet<(usize, SharedString)>,
    /// The sheet was wider than `WIDE_AT` when it was last laid out.
    wide: bool,
    layout: Rc<RefCell<Layout>>,
}

impl EventEmitter<PropertySheetEvent> for PropertySheet {}

impl PropertySheet {
    /// A sheet showing `sections`, every long chip and entry clamped.
    pub fn new(sections: Vec<Section>, cx: &mut Context<Self>) -> Self {
        let mut sheet = Self {
            sections: Vec::new(),
            prepared: Vec::new(),
            left: 0,
            chips_open: HashSet::new(),
            entries_open: HashSet::new(),
            wide: false,
            layout: Rc::default(),
        };
        sheet.prepare(sections, cx);
        sheet
    }

    /// Shows other sections, or the same with new values; equal sections change nothing.
    /// Chips shown whole stay so while their section still holds chips; an entry shown whole
    /// stays so while its section still has its key.
    pub fn set_sections(&mut self, sections: Vec<Section>, cx: &mut Context<Self>) {
        if self.sections == sections {
            return;
        }
        self.prepare(sections, cx);
        let kept = &self.sections;
        self.chips_open
            .retain(|i| matches!(kept.get(*i).map(|s| &s.body), Some(Body::Chips(_))));
        self.entries_open
            .retain(|(i, key)| match kept.get(*i).map(|s| &s.body) {
                Some(Body::Entries(entries)) => entries.iter().any(|entry| &entry.key == key),
                _ => false,
            });
        cx.notify();
    }

    fn prepare(&mut self, sections: Vec<Section>, cx: &mut App) {
        let mut focus: Vec<Vec<FocusHandle>> = std::mem::take(&mut self.prepared)
            .into_iter()
            .map(|prepared| prepared.focus)
            .collect();
        self.prepared = sections
            .iter()
            .enumerate()
            .map(|(i, section)| {
                let reused = focus.get_mut(i).map(std::mem::take).unwrap_or_default();
                prepare(section, reused, cx)
            })
            .collect();
        let weights: Vec<usize> = sections.iter().map(section_weight).collect();
        self.left = left_column_len(&weights);
        // A long Rows body keeps its measure while it stays the same.
        let mut layout = self.layout.borrow_mut();
        let mut old = std::mem::take(&mut layout.windows).into_iter();
        layout.windows = sections
            .iter()
            .enumerate()
            .map(|(i, section)| {
                let kept = old.next().flatten();
                match &section.body {
                    Body::Rows(rows) if rows.len() > WINDOW_FROM => Some(
                        kept.filter(|_| self.sections.get(i) == Some(section))
                            .unwrap_or_else(|| RowsWindow::new(rows.len())),
                    ),
                    _ => None,
                }
            })
            .collect();
        drop(layout);
        self.sections = sections;
    }

    fn toggle_chips(&mut self, section: usize, cx: &mut Context<Self>) {
        if !self.chips_open.remove(&section) {
            self.chips_open.insert(section);
        }
        cx.notify();
    }

    fn toggle_entry(&mut self, section: usize, key: SharedString, cx: &mut Context<Self>) {
        let entry = (section, key);
        if !self.entries_open.remove(&entry) {
            self.entries_open.insert(entry);
        }
        cx.notify();
    }

    /// A section as a `GroupBox`: its heading above, its body on the raised surface.
    fn render_section(
        &self,
        part: &Part<'_>,
        section: &Section,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let theme = cx.theme();
        let body = match &section.body {
            Body::Rows(rows) => self.rows_body(part, rows, window, cx),
            Body::Chips(chips) => {
                let open = self.chips_open.contains(&part.section);
                chip_list(part, chips, open, window, cx)
            }
            Body::Entries(entries) => entry_list(part, entries, &self.entries_open, cx),
            Body::Links(links) => link_list(part, links, cx),
            Body::Lines {
                lines,
                mono,
                copyable,
            } => line_list(part, lines, *mono, *copyable, cx),
            Body::Table(table) => table_view(part, table, cx),
        };
        let count = section.count.then(|| entry_count(&section.body));
        GroupBox::new()
            .fill()
            .id(part.id("section"))
            .gap_1p5()
            .title(heading(part, count, cx))
            .content_style(
                StyleRefinement::default()
                    .gap_2()
                    .p_3()
                    .border_1()
                    .border_color(theme.border),
            )
            .child(body)
            .into_any_element()
    }

    /// A Rows body: whole, or once a long one is measured, its measured height with only the
    /// rows in view laid out ([`place_rows`]).
    fn rows_body(&self, part: &Part<'_>, rows: &[Row], window: &Window, cx: &App) -> AnyElement {
        let key = (
            window_width(window),
            f32::from(window.rem_size()),
            self.wide,
        );
        let mut state = self.layout.borrow_mut();
        let Some(Some(rows_window)) = state.windows.get_mut(part.section) else {
            return rows_list(part, rows, cx);
        };
        let (layout, section, sheet) = (Rc::clone(&self.layout), part.section, part.sheet.clone());
        if rows_window.measured && rows_window.key == key {
            let total = rows_window.ends.last().copied().unwrap_or_default();
            return canvas(
                move |bounds, window, cx| place_rows(&layout, &sheet, section, bounds, window, cx),
                |_, mut rows: Vec<AnyElement>, window, cx| {
                    for row in &mut rows {
                        row.paint(window, cx);
                    }
                },
            )
            .w_full()
            .h(px(total))
            .into_any_element();
        }
        rows_window.measured = false;
        rows_window.key = key;
        rows_window.frame.fill((0., 0.));
        drop(state);
        let recorder = Recorder {
            layout: &self.layout,
            section: part.section,
        };
        let items = rows
            .iter()
            .enumerate()
            .map(|(r, row)| row_item(part, r, row, Some(&recorder), cx));
        v_flex()
            .child(description_list(items))
            .on_prepaint(move |bounds, _, _| measure(&layout, section, bounds))
            .into_any_element()
    }

    /// Rows `range` of section `section` when it is a Rows body, each alone at `width`, to be
    /// laid out as roots.
    fn row_elements(
        &self,
        section: usize,
        range: Range<usize>,
        sheet: &WeakEntity<Self>,
        width: Pixels,
        cx: &App,
    ) -> Vec<AnyElement> {
        let (Some(shown), Some(prepared)) =
            (self.sections.get(section), self.prepared.get(section))
        else {
            return Vec::new();
        };
        let Body::Rows(rows) = &shown.body else {
            return Vec::new();
        };
        let part = Part {
            section,
            title: &shown.title,
            prepared,
            sheet,
        };
        rows.get(range.clone())
            .unwrap_or_default()
            .iter()
            .zip(range)
            .map(|(row, r)| {
                div()
                    .w(width)
                    .child(description_list([row_item(&part, r, row, None, cx)]))
                    .into_any_element()
            })
            .collect()
    }
}

/// What the parts of one section need to draw and to reach the sheet.
struct Part<'a> {
    section: usize,
    title: &'a SharedString,
    prepared: &'a Prepared,
    sheet: &'a WeakEntity<PropertySheet>,
}

impl Part<'_> {
    /// An element id unique on the sheet: the section's index, then `name`.
    fn id(&self, name: &str) -> SharedString {
        format!("property-{}-{name}", self.section).into()
    }
}

/// Tells the sheet's owner `event`.
fn emit(sheet: &WeakEntity<PropertySheet>, event: PropertySheetEvent, cx: &mut App) {
    // Fails only once the sheet is gone, when nobody is left to tell.
    sheet.update(cx, |_, cx| cx.emit(event)).ok();
}

/// A section's heading (the `heading` role), semibold in the text colour, with its count as a
/// muted caption; its accessible name holds both.
fn heading(part: &Part<'_>, count: Option<usize>, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let label = match count {
        Some(count) => SharedString::from(format!("{}, {count}", part.title)),
        None => part.title.clone(),
    };
    h_flex()
        .id(part.id("heading"))
        .role(Role::Heading)
        .aria_level(2)
        .aria_label(label)
        .items_baseline()
        .gap_1p5()
        .min_w_0()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.foreground)
        .child(
            div()
                .min_w_0()
                .whitespace_normal()
                .child(part.title.clone()),
        )
        .when_some(count, |heading, count| {
            heading.child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::NORMAL)
                    .text_color(theme.muted_foreground)
                    .child(count.to_string()),
            )
        })
}

/// A copy button for `value`, telling the owner it copied `label`.
fn copy_button(
    id: SharedString,
    label: SharedString,
    value: SharedString,
    sheet: &WeakEntity<PropertySheet>,
) -> Clipboard {
    let action = SharedString::from(format!("{COPY} {label}"));
    let sheet = sheet.clone();
    Clipboard::new(id)
        .xsmall()
        .tooltip(action.clone())
        .accessibility_label(action)
        .value(value)
        .on_copied(move |value, _, cx| {
            let label = label.clone();
            emit(&sheet, PropertySheetEvent::Copied { label, value }, cx);
        })
}

/// Show more, or Show less while `open`: its accessible name says of `what`, and its expanded
/// state whether it is open.
fn show_more(
    id: SharedString,
    open: bool,
    what: &SharedString,
    toggle: impl Fn(&mut App) + 'static,
) -> Button {
    let word = if open { SHOW_LESS } else { SHOW_MORE };
    Button::new(id)
        .ghost()
        .xsmall()
        .label(word)
        .accessibility_label(SharedString::from(format!("{word}: {what}")))
        .aria_expanded(open)
        .on_click(move |_, _, cx| toggle(cx))
}

/// A value that opens something: in the link colour, underlined, wrapping as a value does. It
/// takes the focus; Enter or Space opens it as a click does, emitting `event`.
fn link_text(
    id: SharedString,
    text: &SharedString,
    mono: bool,
    sheet: &WeakEntity<PropertySheet>,
    event: PropertySheetEvent,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let (color, ring) = (theme.link, theme.ring);
    let (click_sheet, key_sheet) = (sheet.clone(), sheet.clone());
    let key_event = event.clone();
    value_text(text, mono, cx)
        .id(id)
        .role(Role::Link)
        .aria_label(text.clone())
        .tab_index(0)
        .rounded(theme.radius)
        .border_1()
        .border_color(ring.opacity(0.))
        .cursor_pointer()
        .text_color(color)
        .text_decoration_1()
        .text_decoration_color(color.opacity(LINK_LINE))
        .hover(move |link| link.text_decoration_color(color))
        .focus_visible(move |link| link.border_color(ring))
        .on_click(move |_, _, cx| emit(&click_sheet, event.clone(), cx))
        .on_key_down(move |key: &KeyDownEvent, _, cx| {
            if matches!(key.keystroke.key.as_str(), "enter" | "space") {
                emit(&key_sheet, key_event.clone(), cx);
                cx.stop_propagation();
            }
        })
        .into_any_element()
}

/// A value's text: wrapping, in the mono font when `mono`.
fn value_text(value: &SharedString, mono: bool, cx: &App) -> Div {
    div()
        .min_w_0()
        .whitespace_normal()
        .when(mono, |text| {
            text.font_family(cx.theme().mono_font_family.clone())
        })
        .child(value.clone())
}

/// A label of the label column; it keeps a gap to its value.
fn label_cell(label: &SharedString) -> Div {
    div().pr_3().whitespace_normal().child(label.clone())
}

/// A `DescriptionList` of one column: labels beside their values.
fn description_list(items: impl IntoIterator<Item = DescriptionItem>) -> AnyElement {
    DescriptionList::horizontal()
        .bordered(false)
        .columns(1)
        .label_width(rems(LABEL_WIDTH))
        .children(items)
        .into_any_element()
}

fn rows_list(part: &Part<'_>, rows: &[Row], cx: &App) -> AnyElement {
    description_list(
        rows.iter()
            .enumerate()
            .map(|(r, row)| row_item(part, r, row, None, cx)),
    )
}

/// Where the rows of a long Rows body drawn whole tell the sheet where they sat.
struct Recorder<'a> {
    layout: &'a Rc<RefCell<Layout>>,
    section: usize,
}

impl Recorder<'_> {
    /// Notes, while row `row`'s label (`label`) or value prepaints, its height, and the label's
    /// top.
    fn note(
        &self,
        row: usize,
        label: bool,
    ) -> impl FnOnce(Bounds<Pixels>, &mut Window, &mut App) + 'static {
        let (layout, section) = (Rc::clone(self.layout), self.section);
        move |bounds, _, _| {
            let mut layout = layout.borrow_mut();
            if let Some(Some(rows_window)) = layout.windows.get_mut(section)
                && let Some(entry) = rows_window.frame.get_mut(row)
            {
                if label {
                    entry.0 = f32::from(bounds.origin.y);
                }
                entry.1 = entry.1.max(f32::from(bounds.size.height));
            }
        }
    }
}

/// Measures a long Rows body drawn whole this frame (`bounds` is the body's) from where its rows
/// sat.
fn measure(layout: &RefCell<Layout>, section: usize, bounds: Bounds<Pixels>) {
    let mut layout = layout.borrow_mut();
    let Some(Some(rows_window)) = layout.windows.get_mut(section) else {
        return;
    };
    let top = f32::from(bounds.origin.y);
    for ((&(y, height), row_top), end) in rows_window
        .frame
        .iter()
        .zip(&mut rows_window.tops)
        .zip(&mut rows_window.ends)
    {
        *row_top = y - top;
        *end = y - top + height;
    }
    rows_window.width = f32::from(bounds.size.width);
    rows_window.measured = true;
}

/// Lays out and prepaints the rows of a measured long Rows body (`bounds` is the body's) that
/// the clip shows now, each where it was measured, for the canvas to paint. When the body's
/// width moved, or a row lays out at another height than measured, measures every row again
/// first, and has the sheet draw again so that the body takes its new height.
fn place_rows(
    layout: &RefCell<Layout>,
    sheet: &WeakEntity<PropertySheet>,
    section: usize,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let clip = window.content_mask().bounds;
    let from = f32::from(clip.origin.y - bounds.origin.y);
    let to = from + f32::from(clip.size.height);
    let width = bounds.size.width;
    let (range, places, same_width, rows, gap) = {
        let layout = layout.borrow();
        let Some(Some(rows_window)) = layout.windows.get(section) else {
            return Vec::new();
        };
        let range = rows_in(&rows_window.tops, &rows_window.ends, from, to);
        let places: Vec<(f32, f32)> = range
            .clone()
            .filter_map(|r| Some((*rows_window.tops.get(r)?, *rows_window.ends.get(r)?)))
            .collect();
        let same_width = (f32::from(width) - rows_window.width).abs() <= SAME_PLACE;
        (
            range,
            places,
            same_width,
            rows_window.tops.len(),
            rows_window.gap(),
        )
    };
    let elements = |range: Range<usize>, cx: &App| match sheet.upgrade() {
        Some(entity) => entity
            .read(cx)
            .row_elements(section, range, sheet, width, cx),
        None => Vec::new(),
    };
    if same_width {
        let mut drawn = elements(range, cx);
        let heights = lay_out(&mut drawn, width, window, cx);
        let same = heights.len() == places.len()
            && heights
                .iter()
                .zip(&places)
                .all(|(height, (top, end))| (height - (end - top)).abs() <= SAME_PLACE);
        if same {
            prepaint_rows(&mut drawn, &places, bounds, window, cx);
            return drawn;
        }
    }
    let mut all = elements(0..rows, cx);
    let heights = lay_out(&mut all, width, window, cx);
    let (tops, ends) = stack(&heights, gap);
    let range = rows_in(&tops, &ends, from, to);
    let places: Vec<(f32, f32)> = range
        .clone()
        .filter_map(|r| Some((*tops.get(r)?, *ends.get(r)?)))
        .collect();
    let mut drawn: Vec<AnyElement> = all
        .into_iter()
        .skip(range.start)
        .take(range.len())
        .collect();
    prepaint_rows(&mut drawn, &places, bounds, window, cx);
    if let Some(Some(rows_window)) = layout.borrow_mut().windows.get_mut(section) {
        rows_window.tops = tops;
        rows_window.ends = ends;
        rows_window.width = f32::from(width);
    }
    sheet.update(cx, |_, cx| cx.notify()).ok();
    drawn
}

/// Lays out each of `rows` as a root at `width`; returns their heights.
fn lay_out(rows: &mut [AnyElement], width: Pixels, window: &mut Window, cx: &mut App) -> Vec<f32> {
    let space = size(AvailableSpace::Definite(width), AvailableSpace::MinContent);
    rows.iter_mut()
        .map(|row| f32::from(row.layout_as_root(space, window, cx).height))
        .collect()
}

/// Prepaints each of `rows`, laid out, at its top of `places` below the body's top.
fn prepaint_rows(
    rows: &mut [AnyElement],
    places: &[(f32, f32)],
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    for (row, (top, _)) in rows.iter_mut().zip(places) {
        row.prepaint_at(
            point(bounds.origin.x, bounds.origin.y + px(*top)),
            window,
            cx,
        );
    }
}

/// The window's width, which a long Rows body's measure holds for.
fn window_width(window: &Window) -> f32 {
    f32::from(window.viewport_size().width)
}

/// One label/value row; `recorder` notes where it sits, for a long Rows body.
fn row_item(
    part: &Part<'_>,
    r: usize,
    row: &Row,
    recorder: Option<&Recorder<'_>>,
    cx: &App,
) -> DescriptionItem {
    let muted = cx.theme().muted_foreground;
    let line = h_flex()
        .flex_wrap()
        .items_center()
        .gap_x_2()
        .child(row_value(part, r, row, cx))
        .when(!row.secondary.is_empty(), |value| {
            value.child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(row.secondary.clone()),
            )
        })
        .when(row.copyable, |value| {
            let (label, copied) = (row.label.clone(), row.value.clone());
            value.child(copy_button(
                part.id(&format!("row-{r}-copy")),
                label,
                copied,
                part.sheet,
            ))
        });
    let value = v_flex()
        .min_w_0()
        .child(line)
        .when(!row.below.is_empty(), |value| {
            value.child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .whitespace_normal()
                    .child(row.below.clone()),
            )
        });
    let label = label_cell(&row.label);
    let (label, value) = match recorder {
        Some(recorder) => (
            label.on_prepaint(recorder.note(r, true)),
            value.on_prepaint(recorder.note(r, false)),
        ),
        None => (label, value),
    };
    DescriptionItem::new(label.into_any_element()).value(value.into_any_element())
}

/// Whether `row`'s value is a link: it says so and has text.
fn opens(row: &Row) -> bool {
    row.link && !row.value.is_empty()
}

/// A row's value: a link when it opens something, else its text after its tone's dot.
fn row_value(part: &Part<'_>, r: usize, row: &Row, cx: &App) -> AnyElement {
    if opens(row) {
        let event = PropertySheetEvent::LinkActivated {
            section: part.section,
            index: r,
        };
        let id = part.id(&format!("row-{r}-link"));
        return link_text(id, &row.value, row.mono, part.sheet, event, cx);
    }
    let text = value_text(&row.value, row.mono, cx);
    let Some(tone) = row.tone else {
        return text.into_any_element();
    };
    let (dot, word) = tone_colors(tone, cx);
    h_flex()
        .gap_1p5()
        .min_w_0()
        .child(div().size(rems(DOT)).flex_shrink_0().rounded_full().bg(dot))
        .child(text.text_color(word))
        .into_any_element()
}

/// The chips, then Show more when one is long. `open`: they show whole.
fn chip_list(
    part: &Part<'_>,
    chips: &[SharedString],
    open: bool,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let previews = &part.prepared.previews;
    let long = previews.iter().any(Option::is_some);
    let items = chips.iter().enumerate().map(|(c, text)| {
        let preview = previews.get(c).and_then(Option::as_ref).filter(|_| !open);
        chip(part, c, text, preview, window, cx)
    });
    v_flex()
        .items_start()
        .gap_2()
        .child(h_flex().w_full().flex_wrap().gap_1p5().children(items))
        .when(long, |list| {
            let (sheet, section) = (part.sheet.clone(), part.section);
            list.child(show_more(
                part.id("chips-more"),
                open,
                part.title,
                move |cx| {
                    sheet
                        .update(cx, |this, cx| this.toggle_chips(section, cx))
                        .ok();
                },
            ))
        })
        .into_any_element()
}

/// Copies a chip's text and tells the owner.
fn copy_chip(
    sheet: &WeakEntity<PropertySheet>,
    label: &SharedString,
    value: &SharedString,
    cx: &mut App,
) {
    cx.write_to_clipboard(ClipboardItem::new_string(value.to_string()));
    let (label, value) = (label.clone(), value.clone());
    emit(sheet, PropertySheetEvent::Copied { label, value }, cx);
}

/// A chip that copies `text` when pressed. It shows `preview`, cut short, when given; else all of
/// `text`, wrapping.
fn chip(
    part: &Part<'_>,
    c: usize,
    text: &SharedString,
    preview: Option<&SharedString>,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let action = SharedString::from(format!("{COPY} {text}"));
    let tooltip = action.clone();
    let focus = part.prepared.focus.get(c);
    let focused = focus.is_some_and(|focus| focus.is_focused(window));
    let (click_sheet, key_sheet) = (part.sheet.clone(), part.sheet.clone());
    let (click_label, key_label) = (part.title.clone(), part.title.clone());
    let (click_value, key_value) = (text.clone(), text.clone());
    let drawn = preview.cloned().unwrap_or_else(|| text.clone());
    div()
        .id(part.id(&format!("chip-{c}")))
        .role(Role::Button)
        .aria_label(action)
        .when_some(focus, |chip, focus| chip.track_focus(focus))
        .max_w_full()
        .cursor_pointer()
        .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
        .on_click(move |_, _, cx| copy_chip(&click_sheet, &click_label, &click_value, cx))
        .on_key_down(move |event: &KeyDownEvent, _, cx| {
            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                copy_chip(&key_sheet, &key_label, &key_value, cx);
                cx.stop_propagation();
            }
        })
        .child(
            Tag::secondary()
                .max_w_full()
                .font_family(theme.mono_font_family.clone())
                .when(focused, |tag| tag.border_color(theme.ring))
                .child(
                    div()
                        .min_w_0()
                        .map(|text| {
                            if preview.is_some() {
                                text.truncate()
                            } else {
                                text.whitespace_normal()
                            }
                        })
                        .child(drawn),
                ),
        )
        .into_any_element()
}

fn entry_list(
    part: &Part<'_>,
    entries: &[Entry],
    open: &HashSet<(usize, SharedString)>,
    cx: &App,
) -> AnyElement {
    let items = entries.iter().enumerate().map(|(n, entry)| {
        let preview = part.prepared.previews.get(n).and_then(Option::as_ref);
        let expanded = preview.is_some() && open.contains(&(part.section, entry.key.clone()));
        entry_view(part, n, entry, preview, expanded, cx)
    });
    v_flex().gap_2().children(items).into_any_element()
}

/// An entry: its key, muted, over its value — whole, or its preview with Show more.
fn entry_view(
    part: &Part<'_>,
    n: usize,
    entry: &Entry,
    preview: Option<&SharedString>,
    expanded: bool,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let id = part.id(&format!("entry-{n}"));
    let clamped = preview.filter(|_| !expanded);
    let text = clamped.cloned().unwrap_or_else(|| entry.value.clone());
    let key = h_flex()
        .max_w_full()
        .items_center()
        .gap_1()
        .child(
            div()
                .min_w_0()
                .text_sm()
                .text_color(theme.muted_foreground)
                .whitespace_normal()
                .child(entry.key.clone()),
        )
        .when(entry.copyable, |key| {
            let (label, value) = (entry.key.clone(), entry.value.clone());
            key.child(copy_button(
                format!("{id}-copy").into(),
                label,
                value,
                part.sheet,
            ))
        });
    v_flex()
        .id(id.clone())
        .role(Role::Group)
        .aria_label(entry.key.clone())
        .items_start()
        .gap_0p5()
        .child(key)
        .child(
            value_text(&text, entry.mono, cx)
                .w_full()
                .when(clamped.is_some(), |value| value.line_clamp(CLAMP_LINES)),
        )
        .when(preview.is_some(), |el| {
            let (sheet, section, key) = (part.sheet.clone(), part.section, entry.key.clone());
            el.child(show_more(
                format!("{id}-more").into(),
                expanded,
                &entry.key,
                move |cx| {
                    let key = key.clone();
                    sheet
                        .update(cx, |this, cx| this.toggle_entry(section, key, cx))
                        .ok();
                },
            ))
        })
        .into_any_element()
}

/// The links: labelled in a `DescriptionList` when any has a label, else one per line.
fn link_list(part: &Part<'_>, links: &[LinkItem], cx: &App) -> AnyElement {
    let labelled = links.iter().any(|link| !link.label.is_empty());
    let items = links
        .iter()
        .enumerate()
        .map(|(n, link)| (link, link_view(part, n, link, cx)));
    if labelled {
        description_list(items.map(|(link, view)| {
            DescriptionItem::new(label_cell(&link.label).into_any_element()).value(view)
        }))
    } else {
        v_flex()
            .gap_1()
            .children(items.map(|(_, view)| view))
            .into_any_element()
    }
}

/// A link (plain text when it cannot be opened) and its mark.
fn link_view(part: &Part<'_>, n: usize, link: &LinkItem, cx: &App) -> AnyElement {
    let text = if link.openable {
        let event = PropertySheetEvent::LinkActivated {
            section: part.section,
            index: n,
        };
        let id = part.id(&format!("link-{n}"));
        link_text(id, &link.text, false, part.sheet, event, cx)
    } else {
        value_text(&link.text, false, cx).into_any_element()
    };
    h_flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(text)
        .when_some(link.mark.clone(), |row, mark| {
            row.child(Tag::secondary().outline().child(mark))
        })
        .into_any_element()
}

fn line_list(
    part: &Part<'_>,
    lines: &[SharedString],
    mono: bool,
    copyable: bool,
    cx: &App,
) -> AnyElement {
    let items = lines.iter().enumerate().map(|(n, line)| {
        h_flex()
            .items_center()
            .gap_2()
            .child(value_text(line, mono, cx))
            .when(copyable, |row| {
                let id = part.id(&format!("line-{n}-copy"));
                row.child(copy_button(
                    id,
                    part.title.clone(),
                    line.clone(),
                    part.sheet,
                ))
            })
    });
    v_flex().gap_1().children(items).into_any_element()
}

/// The head row (the `heading` role), then each row with its message, a hairline between rows.
fn table_view(part: &Part<'_>, table: &Table, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let widths = &part.prepared.widths;
    let headers = table
        .headers
        .iter()
        .map(|header| cell_text(header).into_any_element());
    let head = cells(widths, headers.collect())
        .pb_1()
        .text_sm()
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.muted_foreground);
    let rows = table.rows.iter().enumerate().map(|(r, row)| {
        let words: Vec<&str> = row.cells.iter().map(|cell| cell.text.as_ref()).collect();
        let drawn = row.cells.iter().map(|cell| cell_view(cell, cx)).collect();
        v_flex()
            .id(part.id(&format!("table-row-{r}")))
            .role(Role::Row)
            .aria_label(SharedString::from(words.join(", ")))
            .py_1()
            .border_t_1()
            .border_color(theme.border)
            .child(cells(widths, drawn))
            .when(!row.message.is_empty(), |el| {
                el.child(
                    div()
                        .pt_0p5()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .whitespace_normal()
                        .child(row.message.clone()),
                )
            })
    });
    v_flex()
        .id(part.id("table"))
        .role(Role::Table)
        .aria_label(part.title.clone())
        .child(head)
        .children(rows)
        .into_any_element()
}

/// `cells` in columns of the given shares, top-aligned; a missing cell leaves its column empty.
fn cells(widths: &[f32], cells: Vec<AnyElement>) -> Div {
    let mut cells = cells.into_iter();
    let columns = widths.iter().map(|width| {
        div()
            .w(relative(*width))
            .flex_shrink_0()
            .min_w_0()
            .overflow_hidden()
            .pr_3()
            .children(cells.next())
    });
    h_flex()
        .w_full()
        .items_start()
        .line_height(rems(CELL_LINE))
        .children(columns)
}

/// The text of a header or a cell: wrapping inside its column, a long word too.
fn cell_text(text: &SharedString) -> Div {
    div().min_w_0().whitespace_normal().child(text.clone())
}

/// A cell: its text, after a dot when it has a tone; the dot stays on the first line.
fn cell_view(cell: &Cell, cx: &App) -> AnyElement {
    let Some(tone) = cell.tone else {
        return cell_text(&cell.text).into_any_element();
    };
    let (dot, text) = tone_colors(tone, cx);
    h_flex()
        .items_start()
        .gap_1p5()
        .min_w_0()
        .child(
            h_flex()
                .h(rems(CELL_LINE))
                .flex_shrink_0()
                .child(div().size(rems(DOT)).rounded_full().bg(dot)),
        )
        .child(cell_text(&cell.text).text_color(text))
        .into_any_element()
}

/// A column of sections while the sheet is wide.
fn column(sections: Vec<AnyElement>) -> Div {
    v_flex().flex_1().min_w_0().gap_4().children(sections)
}

impl Render for PropertySheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sheet = cx.weak_entity();
        let (window, app): (&Window, &App) = (window, cx);
        let mut sections: Vec<AnyElement> = self
            .sections
            .iter()
            .zip(&self.prepared)
            .enumerate()
            .map(|(i, (section, prepared))| {
                let part = Part {
                    section: i,
                    title: &section.title,
                    prepared,
                    sheet: &sheet,
                };
                self.render_section(&part, section, window, app)
            })
            .collect();
        let body = if self.wide && sections.len() > 1 {
            let right = sections.split_off(self.left.min(sections.len()));
            h_flex()
                .items_start()
                .gap_4()
                .child(column(sections))
                .child(column(right))
        } else {
            v_flex().gap_4().children(sections)
        };
        let theme = app.theme();
        v_flex()
            .id("property-sheet")
            .role(Role::Group)
            .aria_label(LABEL)
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                v_flex()
                    .id("property-sheet-sections")
                    .flex_1()
                    .min_h_0()
                    .p_4()
                    .child(body)
                    .overflow_y_scrollbar(),
            )
            .on_prepaint(move |bounds, _, cx| {
                let wide = is_wide(f32::from(bounds.size.width));
                sheet
                    .update(cx, |this, cx| {
                        if this.wide != wide {
                            this.wide = wide;
                            cx.notify();
                        }
                    })
                    .ok();
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Body, CHIP_CHARS, CLAMP_CHARS, COLUMN_MAX_CHARS, COLUMN_MIN_CHARS, Cell, Entry,
        HEADING_LINES, Row, Section, Table, TableRow, Tone, WIDE_AT, chip_preview, column_widths,
        entry_count, is_wide, left_column_len, opens, preview, rows_in, section_weight, stack,
    };

    fn cell(text: &str, tone: Option<Tone>) -> Cell {
        Cell {
            text: text.to_owned().into(),
            tone,
        }
    }

    fn section(body: Body) -> Section {
        Section {
            title: "Section".into(),
            count: true,
            body,
        }
    }

    #[test]
    fn a_short_value_has_no_preview_and_a_long_one_is_cut() {
        assert_eq!(preview("nginx"), None);
        assert_eq!(preview("a\nb\nc"), None);
        assert_eq!(preview("a\nb\nc\nd").as_deref(), Some("a\nb\nc…"));
        let cut = preview(&"x".repeat(CLAMP_CHARS + 1)).unwrap();
        assert_eq!(cut.chars().count(), CLAMP_CHARS + 1);
        assert!(cut.ends_with('…'));
        assert_eq!(preview(&"x".repeat(CLAMP_CHARS)), None);
    }

    #[test]
    fn a_preview_cuts_between_characters() {
        let cut = preview(&"é".repeat(CLAMP_CHARS * 2)).unwrap();
        assert_eq!(cut.chars().filter(|c| *c == 'é').count(), CLAMP_CHARS);
    }

    #[test]
    fn only_a_chip_longer_than_a_line_holds_is_cut() {
        assert_eq!(chip_preview(&"x".repeat(CHIP_CHARS)), None);
        let cut = chip_preview(&"é".repeat(CHIP_CHARS + 1)).unwrap();
        assert_eq!(cut.chars().count(), CHIP_CHARS + 1);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn column_shares_follow_the_longest_text_within_bounds() {
        let table = Table {
            headers: vec!["Type".into(), "Status".into(), "Note".into()],
            rows: vec![TableRow {
                cells: vec![
                    cell("x", None),
                    cell("True", Some(Tone::Positive)),
                    cell(&"n".repeat(COLUMN_MAX_CHARS * 2), None),
                ],
                message: "".into(),
            }],
        };
        let widths = column_widths(&table);
        let total = (4 + 6 + COLUMN_MAX_CHARS) as f32;
        assert_eq!(widths.len(), 3);
        // The header is the floor; the dot counts with its word; a long cell is capped.
        assert!((widths[0] - 4. / total).abs() < 1e-6);
        assert!((widths[1] - 6. / total).abs() < 1e-6);
        assert!((widths[2] - COLUMN_MAX_CHARS as f32 / total).abs() < 1e-6);
        assert!((widths.iter().sum::<f32>() - 1.).abs() < 1e-6);
    }

    #[test]
    fn a_row_longer_than_the_head_adds_a_column_of_the_least_share() {
        let table = Table {
            headers: vec!["Name".into()],
            rows: vec![TableRow {
                cells: vec![cell("web", None), cell("", None)],
                message: "".into(),
            }],
        };
        let widths = column_widths(&table);
        assert_eq!(widths.len(), 2);
        assert!((widths[1] - COLUMN_MIN_CHARS as f32 / 8.).abs() < 1e-6);
        assert!(column_widths(&Table::default()).is_empty());
    }

    #[test]
    fn the_columns_keep_the_order_and_balance_the_weights() {
        assert_eq!(left_column_len(&[]), 0);
        assert_eq!(left_column_len(&[5]), 1);
        assert_eq!(left_column_len(&[2, 2]), 1);
        assert_eq!(left_column_len(&[1, 1, 1, 1]), 2);
        assert_eq!(left_column_len(&[10, 1, 1, 1]), 1);
        assert_eq!(left_column_len(&[1, 1, 1, 9]), 3);
    }

    #[test]
    fn a_section_weighs_its_heading_and_its_lines() {
        let rows = section(Body::Rows(vec![Row::default(); 4]));
        assert_eq!(section_weight(&rows), HEADING_LINES + 4);
        let under = Row {
            below: "Ports 80, 443".into(),
            ..Row::default()
        };
        let rows = section(Body::Rows(vec![under, Row::default()]));
        assert_eq!(
            section_weight(&rows),
            HEADING_LINES + 3,
            "a line under a value"
        );
        let chips = section(Body::Chips(vec!["a".into(); 7]));
        assert_eq!(section_weight(&chips), HEADING_LINES + 3);
        let entries = section(Body::Entries(vec![
            Entry {
                key: "short".into(),
                value: "true".into(),
                ..Entry::default()
            },
            Entry {
                key: "long".into(),
                value: "a\nb\nc\nd\ne".into(),
                ..Entry::default()
            },
        ]));
        // 1 + 1 for the short one; the long one: key, three lines, Show more.
        assert_eq!(section_weight(&entries), HEADING_LINES + 2 + 5);
        let table = section(Body::Table(Table {
            headers: vec!["Type".into()],
            rows: vec![
                TableRow {
                    cells: vec![cell("Ready", None)],
                    message: "".into(),
                },
                TableRow {
                    cells: vec![cell("Synced", None)],
                    message: "Retrying".into(),
                },
            ],
        }));
        assert_eq!(section_weight(&table), HEADING_LINES + 1 + 1 + 2);
    }

    #[test]
    fn a_row_is_a_link_when_it_says_so_and_has_a_value() {
        let row = |value: &str, link| Row {
            value: value.to_owned().into(),
            link,
            ..Row::default()
        };
        assert!(opens(&row("worker-7f2kq", true)));
        assert!(!opens(&row("worker-7f2kq", false)));
        assert!(!opens(&row("", true)), "an empty value is never a link");
    }

    #[test]
    fn a_heading_counts_the_entries_of_its_body() {
        assert_eq!(entry_count(&Body::Chips(vec!["a".into(); 3])), 3);
        let lines = Body::Lines {
            lines: vec!["a".into(); 2],
            mono: true,
            copyable: false,
        };
        assert_eq!(entry_count(&lines), 2);
        let table = Body::Table(Table {
            headers: vec!["Type".into()],
            rows: vec![TableRow::default()],
        });
        assert_eq!(entry_count(&table), 1);
    }

    #[test]
    fn two_columns_only_above_the_threshold() {
        assert!(!is_wide(WIDE_AT));
        assert!(is_wide(WIDE_AT + 1.));
        assert!(!is_wide(420.));
    }

    #[test]
    fn the_rows_in_a_span_are_those_that_reach_into_it() {
        // Rows of 20 pixels with 4 between them.
        let tops: Vec<f32> = (0..10u8).map(|r| f32::from(r) * 24.).collect();
        let ends: Vec<f32> = tops.iter().map(|top| top + 20.).collect();
        assert_eq!(rows_in(&tops, &ends, 0., 24.), 0..1);
        // The gap after a row reaches none; a pixel into the next row reaches it.
        assert_eq!(rows_in(&tops, &ends, 20., 49.), 1..3);
        assert_eq!(rows_in(&tops, &ends, -100., 1000.), 0..10);
        assert_eq!(rows_in(&tops, &ends, 1000., 2000.), 10..10);
        assert_eq!(rows_in(&tops, &ends, -200., -100.), 0..0);
    }

    #[test]
    fn stacked_rows_sit_one_gap_apart() {
        let (tops, ends) = stack(&[20., 45.5, 20.], 4.);
        assert_eq!(tops, vec![0., 24., 73.5]);
        assert_eq!(ends, vec![20., 69.5, 93.5]);
        assert_eq!(stack(&[], 4.), (vec![], vec![]));
    }
}
