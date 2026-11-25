//! The Kit's `DataTable`: a virtualized table driven by a `TableDelegate` and its `TableState`.
//! Forty crates, more than fit, so the body scrolls; the header stays. Click a sort icon to sort
//! by that column (descending, ascending, then back to the original order: the delegate sorts its
//! rows in `perform_sort`); click a row, or use the arrow keys, to select it. The line above the
//! table follows the selection by observing the state.

use gc_showcase::gpui_kit::component::table::{
    Column, ColumnSort, DataTable, TableDelegate, TableState,
};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gc_showcase::gpui_kit::prelude::FluentBuilder as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div, px,
};
use gc_showcase::{Showcase, Subject, stage};

const OWNERS: [&str; 5] = ["gpui", "tokio", "serde", "rayon", "clap"];
const PARTS: [&str; 8] = [
    "core", "macros", "utils", "derive", "test", "cli", "web", "ffi",
];
const LICENSES: [&str; 3] = ["MIT", "Apache-2.0", "MIT OR Apache-2.0"];

struct Crate {
    /// Position in the original order, which `ColumnSort::Default` restores.
    id: usize,
    name: String,
    license: &'static str,
    downloads: u32,
    issues: u32,
}

/// Forty crates with fixed, varied numbers: the same table on every render.
fn crates() -> Vec<Crate> {
    (0..OWNERS.len() * PARTS.len())
        .map(|id| Crate {
            id,
            name: format!("{}-{}", OWNERS[id / PARTS.len()], PARTS[id % PARTS.len()]),
            license: LICENSES[id % LICENSES.len()],
            downloads: (id as u32 * 7_919) % 90_000 + 1_200,
            issues: (id as u32 * 37) % 120,
        })
        .collect()
}

struct Crates {
    rows: Vec<Crate>,
}

impl TableDelegate for Crates {
    fn columns_count(&self, _: &App) -> usize {
        4
    }

    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        match col_ix {
            0 => Column::new("name", "Name").width(px(170.)).sortable(),
            1 => Column::new("license", "License").width(px(160.)),
            2 => Column::new("downloads", "Downloads")
                .width(px(130.))
                .descending(),
            _ => Column::new("issues", "Issues").width(px(100.)).sortable(),
        }
    }

    /// `Column::text_right` only records the alignment; the delegate draws numbers flush right.
    fn render_th(
        &mut self,
        col_ix: usize,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        numeric(col_ix, self.column(col_ix, cx).name)
    }

    fn perform_sort(
        &mut self,
        col_ix: usize,
        sort: ColumnSort,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) {
        match (col_ix, sort) {
            (_, ColumnSort::Default) => self.rows.sort_by_key(|row| row.id),
            (0, _) => self.rows.sort_by(|a, b| a.name.cmp(&b.name)),
            (2, _) => self.rows.sort_by_key(|row| row.downloads),
            _ => self.rows.sort_by_key(|row| row.issues),
        }
        if sort == ColumnSort::Descending {
            self.rows.reverse();
        }
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let row = &self.rows[row_ix];
        let text = match col_ix {
            0 => row.name.clone(),
            1 => row.license.to_owned(),
            2 => format!("{},{:03}", row.downloads / 1000, row.downloads % 1000),
            _ => row.issues.to_string(),
        };
        numeric(col_ix, text)
    }
}

/// The cell's content, flush right in the number columns (Downloads, Issues).
fn numeric(col_ix: usize, text: impl Into<SharedString>) -> Div {
    h_flex()
        .size_full()
        .when(col_ix >= 2, |cell| cell.justify_end())
        .child(text.into())
}

struct DataTableSortable {
    table: Entity<TableState<Crates>>,
    _observe: Subscription,
}

impl Render for DataTableSortable {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let table = self.table.read(cx);
        let selected = match table.selected_row() {
            Some(ix) => format!("Selected: {}", table.delegate().rows[ix].name),
            None => "No row selected".to_owned(),
        };

        stage(cx).child(
            v_flex()
                .size_full()
                .gap_3()
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(selected),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .child(DataTable::new(&self.table).stripe(true)),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let mut rows = crates();
        // The downloads column starts sorted descending; the rows have to match.
        rows.sort_by_key(|row| std::cmp::Reverse(row.downloads));
        let table = cx.new(|cx| {
            let mut state = TableState::new(Crates { rows }, window, cx);
            state.set_selected_row(1, cx);
            state
        });
        let _observe = cx.observe(&table, |_, _, cx| cx.notify());
        DataTableSortable { table, _observe }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "data-table-sortable",
        title: "Data table, sortable",
        subject: Subject::Component("DataTable"),
        size: (640, 380),
        source: include_str!("data_table_sortable.rs"),
        build,
    }
}
