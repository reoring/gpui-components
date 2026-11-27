//! The `live-table` template while the rows are still arriving and none has come yet: the real
//! header on the fitted columns, over skeleton rows of a real row's height aligned to those
//! columns, so nothing moves when the first rows land. A header click still asks for a sort:
//! this example answers with the new arrow.

use std::rc::Rc;

use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Subscription, Window,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::live_table::{
    ColumnKind, ColumnSpec, EmptyState, LiveTable, LiveTableEvent, RowSource, SortDirection,
    ToneMark,
};

/// The list before its first row arrived.
struct NoRows;

impl RowSource for NoRows {
    fn len(&self) -> usize {
        0
    }

    fn row_id(&self, _: usize) -> SharedString {
        SharedString::default()
    }

    fn index_of(&self, _: &str) -> Option<usize> {
        None
    }

    fn cell(&self, _: usize, _: usize) -> SharedString {
        SharedString::default()
    }
}

/// The column the rows are sorted by, and in which direction.
type Sort = Option<(usize, SortDirection)>;

fn columns(sort: Sort) -> Vec<ColumnSpec> {
    let column = |ix: usize, title: &'static str, kind, width| ColumnSpec {
        title: title.into(),
        kind,
        sort: sort
            .filter(|(column, _)| *column == ix)
            .map(|(_, direction)| direction),
        width,
        primary: title == "Name",
        quiet: title == "Queue",
        mark: ToneMark::Dot,
    };
    vec![
        column(0, "Name", ColumnKind::Text, Some(280.)),
        column(1, "Steps", ColumnKind::Short, None),
        column(2, "Status", ColumnKind::Short, Some(170.)),
        column(3, "Attempts", ColumnKind::Number, None),
        column(4, "Age", ColumnKind::Age, None),
    ]
}

struct LiveTableLoading {
    table: Entity<LiveTable>,
    _events: Subscription,
}

impl Render for LiveTableLoading {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(self.table.clone())
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let sort = Some((0, SortDirection::Ascending));
        let table = cx.new(|cx| {
            LiveTable::new(
                "Jobs",
                columns(sort),
                Rc::new(NoRows),
                EmptyState::Arriving,
                window,
                cx,
            )
        });
        let _events = cx.subscribe(&table, |_, table, event: &LiveTableEvent, cx| {
            if let LiveTableEvent::SortRequested { column, direction } = event {
                let sort = direction.map(|direction| (*column, direction));
                table.update(cx, |table, cx| table.set_columns(columns(sort), cx));
            }
        });
        LiveTableLoading { table, _events }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "live-table-loading",
        title: "Live table, loading",
        subject: Subject::Template("live-table"),
        size: (1100, 640),
        source: include_str!("live_table_loading.rs"),
        build,
    }
}
