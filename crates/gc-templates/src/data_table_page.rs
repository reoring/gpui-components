//! Data table page: local search, typed stable sorting, persistent selection and pagination.
//!
//! # Use
//! Mount `cx.new(|cx| DataTablePage::new(rows, options, window, cx))` in a sized region
//! under the Kit `Root`. Subscribe to `DataTableEvent` to persist user choices. Rows need unique,
//! stable ids. Selection belongs to ids, never page positions; `selected()` includes hidden rows.
//! The header checkbox selects or clears every row of the current results, on every page, and
//! reports each row that changed with its own `SelectionChanged`.
//! The stateless Kit `Table` parts leave filtering, sorting and paging here, without a second
//! delegate/selection model. Only a page is rendered; this is not a virtualized remote table.
//! Rows that are many (thousands and more), replaced while a person reads them, or sorted and
//! filtered by the application belong in the `live-table` template, which reads them in place
//! and draws only the rows in view.
//!
//! # Adapt
//! Change `Row`, `Column` and the cells together. Search covers name and owner. Text sorting is
//! case-sensitive; status sorts Active / Paused / Archived. Dates are caller-supplied ISO strings
//! (`YYYY-MM-DD`), sorted lexically, not parsed. Page sizes of zero are normalized to one.
//! `TITLE`, `SUBTITLE` and `EMPTY_RESULTS` are the page's words.
//!
//! Dense values line up: counts are flush right with their thousands grouped
//! ([`group_digits`]), and counts and dates use tabular figures. Column titles are secondary
//! text, the sorted one in the text colour with its arrow on the side away from the cells' edge,
//! so sorting never moves a title. A selected row takes the theme's table selection fill (as in
//! `live-table`) beside its checked box; long names and owners end in an ellipsis. The line
//! under the table says nothing until a row is selected ([`selection_summary`]).
//!
//! # Keys
//! Kit inputs and buttons retain their normal keyboard behavior. Search updates on Change;
//! Enter does not submit, so the web platform's duplicate single-line Enter has no effect.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::table::{Table, TableBody, TableCell, TableHead, TableHeader, TableRow};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AppContext as _, Context, Div, Entity, EventEmitter, FontFeatures, FontWeight, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div, px,
};
use std::collections::BTreeSet;
use std::sync::Arc;

const SELECT_WIDTH: f32 = 44.;
const OWNER_WIDTH: f32 = 152.;
const NUMBER_WIDTH: f32 = 108.;
const STATUS_WIDTH: f32 = 120.;
const DATE_WIDTH: f32 = 140.;
/// Room for the result count, so the status filter beside it does not move as the count changes.
const COUNT_WIDTH: f32 = 96.;
const TITLE: &str = "Data explorer";
const SUBTITLE: &str = "Search, organize and select your records.";
const EMPTY_RESULTS: &str = "No matching records. Try another search or status.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Active,
    Paused,
    Archived,
}
impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Active => "Active",
            Self::Paused => "Paused",
            Self::Archived => "Archived",
        }
    }
}
#[derive(Clone, Debug)]
pub struct Row {
    pub id: u64,
    pub name: SharedString,
    pub owner: SharedString,
    pub records: u64,
    pub status: Status,
    pub date: SharedString,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Name,
    Owner,
    Records,
    Status,
    Date,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    pub column: Column,
    pub descending: bool,
}
pub struct TableOptions {
    pub query: SharedString,
    pub status: Option<Status>,
    pub sort: Sort,
    pub page_size: usize,
    pub selected: BTreeSet<u64>,
}
impl Default for TableOptions {
    fn default() -> Self {
        Self {
            query: "".into(),
            status: None,
            sort: Sort {
                column: Column::Name,
                descending: false,
            },
            page_size: 8,
            selected: BTreeSet::new(),
        }
    }
}
#[derive(Clone, Debug)]
pub enum DataTableEvent {
    QueryChanged(SharedString),
    StatusChanged(Option<Status>),
    Sorted(Sort),
    SelectionChanged { id: u64, selected: bool },
    PageChanged(usize),
}

/// Source indices matching both predicates, in source order; an empty query matches all.
pub fn filter_rows(rows: &[Row], query: &str, status: Option<Status>) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    rows.iter()
        .enumerate()
        .filter_map(|(ix, row)| {
            (status.is_none_or(|status| row.status == status)
                && (query.is_empty()
                    || row.name.to_lowercase().contains(&query)
                    || row.owner.to_lowercase().contains(&query)))
            .then_some(ix)
        })
        .collect()
}
/// Stable in both directions: equal keys retain incoming order. Indices must refer to `rows`.
pub fn sort_rows(rows: &[Row], indices: &mut [usize], sort: Sort) {
    indices.sort_by(|&a, &b| {
        let (a, b) = (&rows[a], &rows[b]);
        let order = match sort.column {
            Column::Name => a.name.cmp(&b.name),
            Column::Owner => a.owner.cmp(&b.owner),
            Column::Records => a.records.cmp(&b.records),
            Column::Status => a.status.cmp(&b.status),
            Column::Date => a.date.cmp(&b.date),
        };
        if sort.descending {
            order.reverse()
        } else {
            order
        }
    });
}
pub fn page_count(count: usize, size: usize) -> usize {
    count.div_ceil(size.max(1))
}
/// Out-of-range pages return an empty slice (the view resets its page when filtering).
pub fn page_slice<T>(rows: &[T], page: usize, size: usize) -> &[T] {
    let size = size.max(1);
    let start = page.saturating_mul(size).min(rows.len());
    &rows[start..start.saturating_add(size).min(rows.len())]
}
/// Selection survives every projection; call only for an explicit user selection change.
pub fn select_row(selected: &mut BTreeSet<u64>, id: u64, checked: bool) {
    if checked {
        selected.insert(id);
    } else {
        selected.remove(&id);
    }
}
/// Select or clear every id of a projection; returns the ids whose state changed, in order.
pub fn select_all(
    selected: &mut BTreeSet<u64>,
    ids: impl IntoIterator<Item = u64>,
    checked: bool,
) -> Vec<u64> {
    ids.into_iter()
        .filter(|&id| {
            if checked {
                selected.insert(id)
            } else {
                selected.remove(&id)
            }
        })
        .collect()
}
/// "1 result", "48 results", "1,204 results".
pub fn results_label(count: usize) -> String {
    match count {
        1 => "1 result".into(),
        count => format!("{} results", group_digits(count as u64)),
    }
}
/// A count with its thousands grouped: `12`, `1,204`, `1,234,567`.
pub fn group_digits(value: u64) -> String {
    let digits = value.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}
/// The line under the table: nothing while nothing is selected, `3 selected` while every
/// selected row is among the results, else how many of them are.
pub fn selection_summary(selected: usize, in_results: usize) -> Option<String> {
    match selected {
        0 => None,
        selected if in_results == selected => Some(format!("{selected} selected")),
        selected => Some(format!(
            "{selected} selected · {in_results} in these results"
        )),
    }
}
/// A header's tooltip (its button's description): the order shown, and what a press does.
fn sort_hint(label: &str, sorted: Option<bool>) -> String {
    match sorted {
        None => format!("Sort by {label}"),
        Some(false) => "Sorted ascending; press to sort descending".into(),
        Some(true) => "Sorted descending; press to sort ascending".into(),
    }
}
/// Numbers are flush right, so their digits line up; every other column is flush left.
fn is_numeric(column: Column) -> bool {
    column == Column::Records
}
/// Digits of one width (OpenType `tnum`), so counts and dates line up from row to row.
fn tabular_figures() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

fn cell(width: f32, content: impl IntoElement) -> TableCell {
    TableCell::new().min_w_0().w(px(width)).child(content)
}

/// Text that ends with an ellipsis where its cell does.
fn cut(text: SharedString) -> Div {
    div().min_w_0().truncate().child(text)
}

pub struct DataTablePage {
    rows: Vec<Row>,
    options: TableOptions,
    indices: Vec<usize>,
    page: usize,
    input: Entity<InputState>,
    _input_events: Subscription,
}
impl EventEmitter<DataTableEvent> for DataTablePage {}
impl DataTablePage {
    pub fn new(
        rows: Vec<Row>,
        mut options: TableOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        options
            .selected
            .retain(|id| rows.iter().any(|row| row.id == *id));
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search name or owner")
                .default_value(options.query.clone())
        });
        let _input_events = cx.subscribe(&input, |this, input, event, cx| {
            if let InputEvent::Change = event {
                this.options.query = input.read(cx).value();
                this.refresh();
                cx.emit(DataTableEvent::QueryChanged(this.options.query.clone()));
                cx.notify();
            }
        });
        let mut this = Self {
            rows,
            options,
            indices: Vec::new(),
            page: 0,
            input,
            _input_events,
        };
        this.refresh();
        this
    }
    pub fn selected(&self) -> &BTreeSet<u64> {
        &self.options.selected
    }
    fn refresh(&mut self) {
        self.indices = filter_rows(&self.rows, &self.options.query, self.options.status);
        sort_rows(&self.rows, &mut self.indices, self.options.sort);
        self.page = 0;
    }
    fn sort(&mut self, column: Column, cx: &mut Context<Self>) {
        let descending = self.options.sort.column == column && !self.options.sort.descending;
        self.options.sort = Sort { column, descending };
        self.refresh();
        cx.emit(DataTableEvent::Sorted(self.options.sort));
        cx.notify();
    }
    fn header(
        &self,
        column: Column,
        label: &'static str,
        width: Option<f32>,
        cx: &Context<Self>,
    ) -> TableHead {
        let sort = self.options.sort;
        let sorted = (sort.column == column).then_some(sort.descending);
        let numeric = is_numeric(column);
        let theme = cx.theme();
        // Titles are secondary text; the sorted column's reads in the text colour.
        let title_color = if sorted.is_some() {
            theme.foreground
        } else {
            theme.muted_foreground
        };
        let arrow = sorted.map(|descending| {
            Icon::new(if descending {
                IconName::ArrowDown
            } else {
                IconName::ArrowUp
            })
            .xsmall()
        });
        // Pull the button out by its own padding (a small button's `px_2`) so its label lines up
        // with the cell text below it. The arrow sits on the side away from that edge, so
        // sorting never moves the label: after it on the left, before it over the numbers.
        let button = Button::new(label)
            .ghost()
            .small()
            .label(label)
            .text_color(title_color)
            .map(|button| {
                if numeric {
                    button
                        .mr_neg_2()
                        .when_some(arrow, |button, arrow| button.icon(arrow))
                } else {
                    button.ml_neg_2().children(arrow)
                }
            })
            .tooltip(sort_hint(label, sorted))
            .on_click(cx.listener(move |this, _, _, cx| this.sort(column, cx)));
        TableHead::new()
            .min_w_0()
            .when_some(width, |cell, width| cell.w(px(width)).flex_shrink_0())
            .when(width.is_none(), |cell| cell.flex_1())
            .when(numeric, TableHead::text_right)
            .child(button)
    }
}
impl Render for DataTablePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let statuses = [
            None,
            Some(Status::Active),
            Some(Status::Paused),
            Some(Status::Archived),
        ];
        let status_filter = TabBar::new("status-filter")
            .segmented()
            .small()
            .selected_index(
                statuses
                    .iter()
                    .position(|status| *status == self.options.status)
                    .unwrap_or(0),
            )
            .children(statuses.map(|status| Tab::new().label(status.map_or("All", Status::label))))
            .on_click(cx.listener(move |this, ix, _, cx| {
                this.options.status = statuses[*ix];
                this.refresh();
                cx.emit(DataTableEvent::StatusChanged(this.options.status));
                cx.notify();
            }));
        // The frame clips to a rectangle, not to its rounded corners, so the rows that paint a
        // fill there round their own corners to fit inside its border.
        let inner_radius = (theme.radius_lg - px(1.)).max(px(0.));
        let visible_selected = self
            .indices
            .iter()
            .filter(|&&ix| self.options.selected.contains(&self.rows[ix].id))
            .count();
        let all_selected = !self.indices.is_empty() && visible_selected == self.indices.len();
        let select_all_box = Checkbox::new("select-all")
            .checked(all_selected)
            .disabled(self.indices.is_empty())
            .accessibility_label("Select all results")
            .on_click(cx.listener(move |this, checked, _, cx| {
                let ids: Vec<u64> = this.indices.iter().map(|&ix| this.rows[ix].id).collect();
                for id in select_all(&mut this.options.selected, ids, *checked) {
                    cx.emit(DataTableEvent::SelectionChanged {
                        id,
                        selected: *checked,
                    });
                }
                cx.notify();
            }));
        let figures = tabular_figures();
        let header = TableRow::new()
            .rounded_t(inner_radius)
            .bg(theme.table_head)
            .child(
                TableHead::new()
                    .min_w_0()
                    .w(px(SELECT_WIDTH))
                    .child(select_all_box),
            )
            .child(self.header(Column::Name, "Name", None, cx))
            .child(self.header(Column::Owner, "Owner", Some(OWNER_WIDTH), cx))
            .child(self.header(Column::Records, "Records", Some(NUMBER_WIDTH), cx))
            .child(self.header(Column::Status, "Status", Some(STATUS_WIDTH), cx))
            .child(self.header(Column::Date, "Updated", Some(DATE_WIDTH), cx));
        let page = page_slice(&self.indices, self.page, self.options.page_size);
        let last = page.len().saturating_sub(1);
        let empty = TableRow::new().rounded_b(inner_radius).child(
            TableCell::new()
                .flex_1()
                .py_8()
                .justify_center()
                .text_color(muted)
                .child(EMPTY_RESULTS),
        );
        let body = TableBody::new()
            .when(self.indices.is_empty(), |body| body.child(empty))
            .children(page.iter().enumerate().map(|(n, &ix)| {
                let row = &self.rows[ix];
                let id = row.id;
                let selected = self.options.selected.contains(&id);
                let tag = match row.status {
                    Status::Active => Tag::success(),
                    Status::Paused => Tag::warning(),
                    Status::Archived => Tag::secondary(),
                };
                let checkbox = Checkbox::new(("select", ix))
                    .checked(selected)
                    .accessibility_label(format!("Select {}", row.name))
                    .on_click(cx.listener(move |this, checked, _, cx| {
                        select_row(&mut this.options.selected, id, *checked);
                        cx.emit(DataTableEvent::SelectionChanged {
                            id,
                            selected: *checked,
                        });
                        cx.notify();
                    }));
                // Selection is the table's selected fill, the same as `live-table`'s, with the
                // checkbox beside it so colour is not the only sign; other rows answer the pointer.
                TableRow::new()
                    .id(("record", id))
                    .when(n == last, |row| row.rounded_b(inner_radius))
                    .map(|row| {
                        if selected {
                            row.bg(theme.table_active)
                        } else {
                            let hover = theme.table_hover;
                            row.hover(move |style| style.bg(hover))
                        }
                    })
                    .child(cell(SELECT_WIDTH, checkbox))
                    .child(
                        TableCell::new()
                            .min_w_0()
                            .flex_1()
                            .child(cut(row.name.clone())),
                    )
                    .child(cell(OWNER_WIDTH, cut(row.owner.clone())))
                    .child(
                        cell(NUMBER_WIDTH, group_digits(row.records))
                            .text_right()
                            .font_features(figures.clone()),
                    )
                    .child(cell(
                        STATUS_WIDTH,
                        tag.small()
                            .outline()
                            .text_color(theme.foreground)
                            .child(row.status.label()),
                    ))
                    .child(
                        cell(DATE_WIDTH, row.date.clone())
                            .text_color(muted)
                            .font_features(figures.clone()),
                    )
            }));
        let pages = page_count(self.indices.len(), self.options.page_size);
        let summary = selection_summary(self.options.selected.len(), visible_selected);
        let page_label = format!(
            "Page {} of {}",
            if pages == 0 { 0 } else { self.page + 1 },
            pages
        );
        let previous = self.page.saturating_sub(1);
        let next = (self.page + 1).min(pages.saturating_sub(1));
        let paging = h_flex()
            .gap_2()
            .children(
                [("Previous", previous), ("Next", next)].map(|(label, target)| {
                    Button::new(label)
                        .small()
                        .label(label)
                        .disabled(target == self.page || pages == 0)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.page = target;
                            cx.emit(DataTableEvent::PageChanged(target));
                            cx.notify();
                        }))
                }),
            );
        let search = Input::new(&self.input)
            .cleanable(true)
            .prefix(Icon::new(IconName::Search).small());
        let title = div()
            .text_2xl()
            .font_weight(FontWeight::SEMIBOLD)
            .child(TITLE);
        let subtitle = div().text_sm().text_color(muted).child(SUBTITLE);
        let results = div()
            .w(px(COUNT_WIDTH))
            .flex_shrink_0()
            .text_right()
            .text_sm()
            .text_color(muted)
            .font_features(figures.clone())
            .child(results_label(self.indices.len()));
        let table = Table::new()
            .small()
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius_lg)
            .accessibility_label("Records")
            .child(TableHeader::new().rounded_t(inner_radius).child(header))
            .child(body);
        v_flex()
            .size_full()
            .gap_6()
            .child(v_flex().gap_1().child(title).child(subtitle))
            .child(
                h_flex()
                    .gap_3()
                    .child(div().flex_1().child(search))
                    .child(status_filter)
                    .child(results),
            )
            .child(table)
            .child(
                h_flex()
                    .justify_between()
                    .gap_3()
                    .text_sm()
                    .text_color(muted)
                    .font_features(figures)
                    // Nothing selected says nothing; the page controls keep their place.
                    .child(div().min_w_0().truncate().children(summary))
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .gap_3()
                            .child(page_label)
                            .child(paging),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Column, Row, Sort, Status, filter_rows, group_digits, is_numeric, page_count, page_slice,
        results_label, select_all, select_row, selection_summary, sort_hint, sort_rows,
    };
    use std::collections::BTreeSet;
    fn rows() -> Vec<Row> {
        [
            (1, "Beta", "Ada", 12, Status::Paused, "2026-02-01"),
            (2, "Alpha", "Grace", 2, Status::Active, "2026-01-12"),
            (3, "Alpha", "ADA", 12, Status::Archived, "2026-01-02"),
        ]
        .into_iter()
        .map(|(id, name, owner, records, status, date)| Row {
            id,
            name: name.into(),
            owner: owner.into(),
            records,
            status,
            date: date.into(),
        })
        .collect()
    }
    #[test]
    fn filter_combines_case_insensitive_columns_and_status() {
        let rows = rows();
        assert_eq!(filter_rows(&rows, " aDa ", None), [0, 2]);
        assert_eq!(filter_rows(&rows, "ALP", Some(Status::Active)), [1]);
        assert!(filter_rows(&rows, "12", None).is_empty());
        assert_eq!(filter_rows(&rows, "", None), [0, 1, 2]);
        assert!(filter_rows(&rows, "missing", None).is_empty());
    }
    #[test]
    fn every_column_sorts_by_its_type_and_keeps_ties_in_both_directions() {
        let rows = rows();
        for (column, ascending, descending) in [
            (Column::Name, [1, 2, 0], [0, 1, 2]),
            (Column::Owner, [2, 0, 1], [1, 0, 2]),
            (Column::Records, [1, 0, 2], [0, 2, 1]),
            (Column::Status, [1, 0, 2], [2, 0, 1]),
            (Column::Date, [2, 1, 0], [0, 1, 2]),
        ] {
            for (descending, expected) in [(false, ascending), (true, descending)] {
                let mut indices = vec![0, 1, 2];
                sort_rows(&rows, &mut indices, Sort { column, descending });
                assert_eq!(indices, expected);
                let ties = vec![rows[0].clone(); 3];
                let mut indices = vec![2, 0, 1];
                sort_rows(&ties, &mut indices, Sort { column, descending });
                assert_eq!(indices, [2, 0, 1]);
            }
        }
    }
    #[test]
    fn pages_cover_empty_partial_out_of_range_and_zero_size() {
        assert_eq!(page_count(0, 8), 0);
        assert_eq!(page_count(17, 8), 3);
        assert_eq!(page_count(16, 8), 2);
        assert_eq!(page_count(3, 0), 3);
        assert_eq!(page_slice(&[1, 2, 3], 1, 2), [3]);
        assert!(page_slice(&[1, 2], usize::MAX, 2).is_empty());
        assert_eq!(page_slice(&[1, 2], 1, 0), [2]);
    }
    #[test]
    fn selection_is_by_id_and_survives_filter_sort_and_pages() {
        let rows = rows();
        let mut selected = BTreeSet::new();
        select_row(&mut selected, 1, true);
        let mut indices = filter_rows(&rows, "Alpha", None);
        sort_rows(
            &rows,
            &mut indices,
            Sort {
                column: Column::Records,
                descending: true,
            },
        );
        assert!(
            page_slice(&indices, 0, 1)
                .iter()
                .all(|&ix| !selected.contains(&rows[ix].id))
        );
        assert_eq!(selected, BTreeSet::from([1]));
        assert!(
            filter_rows(&rows, "", None)
                .iter()
                .any(|&ix| selected.contains(&rows[ix].id))
        );
        select_row(&mut selected, 1, false);
        assert!(selected.is_empty());
    }
    #[test]
    fn select_all_covers_the_results_and_reports_only_changes() {
        let rows = rows();
        let mut selected = BTreeSet::from([1, 3]);
        let alpha = filter_rows(&rows, "Alpha", None);
        let ids = || alpha.iter().map(|&ix| rows[ix].id);
        assert_eq!(select_all(&mut selected, ids(), true), [2]);
        assert_eq!(selected, BTreeSet::from([1, 2, 3]));
        assert!(select_all(&mut selected, ids(), true).is_empty());
        // Clearing the results keeps the selection outside them.
        assert_eq!(select_all(&mut selected, ids(), false), [2, 3]);
        assert_eq!(selected, BTreeSet::from([1]));
    }
    #[test]
    fn result_count_is_singular_for_one() {
        assert_eq!(results_label(0), "0 results");
        assert_eq!(results_label(1), "1 result");
        assert_eq!(results_label(48), "48 results");
        assert_eq!(results_label(1_204), "1,204 results");
    }
    #[test]
    fn counts_group_their_thousands() {
        assert_eq!(group_digits(0), "0");
        assert_eq!(group_digits(999), "999");
        assert_eq!(group_digits(1_000), "1,000");
        assert_eq!(group_digits(12_034), "12,034");
        assert_eq!(group_digits(1_234_567), "1,234,567");
    }
    #[test]
    fn the_summary_is_absent_without_a_selection_and_counts_hidden_rows_only_when_some_are() {
        assert_eq!(selection_summary(0, 0), None);
        assert_eq!(selection_summary(3, 3).as_deref(), Some("3 selected"));
        assert_eq!(
            selection_summary(3, 1).as_deref(),
            Some("3 selected · 1 in these results")
        );
    }
    #[test]
    fn a_header_says_what_its_press_does_and_only_records_are_flush_right() {
        assert_eq!(sort_hint("Owner", None), "Sort by Owner");
        assert_eq!(
            sort_hint("Owner", Some(false)),
            "Sorted ascending; press to sort descending"
        );
        assert_eq!(
            sort_hint("Owner", Some(true)),
            "Sorted descending; press to sort ascending"
        );
        assert!(is_numeric(Column::Records));
        for column in [Column::Name, Column::Owner, Column::Status, Column::Date] {
            assert!(!is_numeric(column));
        }
    }
}
