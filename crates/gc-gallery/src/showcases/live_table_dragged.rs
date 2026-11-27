//! The `live-table` template after a person dragged the edge between Queue and Name to the
//! right: built through [`LiveTable::resize_column`], the path a released drag takes. Queue is
//! 224 px wide, as the edge left it; Name, the text column right of the edge, gave that width
//! back; the short columns kept their widths, and the columns still end flush with the table's
//! right edge. Drag another edge, or click a header to sort.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::rc::Rc;

use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Subscription, Window,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::live_table::{
    ColumnKind, ColumnSpec, EmptyState, LiveTable, LiveTableEvent, RowSource, SortDirection, Tone,
    ToneMark,
};

/// Queue, name, steps, status, its tone, attempts and age in minutes of each job.
type Job = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Tone,
    u32,
    u64,
);

const JOBS: [Job; 12] = [
    (
        "billing",
        "invoice-export-6d8c9f7b5d-q8m7r",
        "2/3",
        "Running",
        Tone::Success,
        1,
        3_120,
    ),
    (
        "billing",
        "invoice-export-6d8c9f7b5d-x2k4p",
        "1/3",
        "Failed",
        Tone::Danger,
        4,
        3_120,
    ),
    (
        "default",
        "cache-warmup-589f44dc88-cnmcx",
        "1/1",
        "Running",
        Tone::Success,
        1,
        7_200,
    ),
    (
        "default",
        "nightly-backup-of-the-primary-database",
        "4/4",
        "Completed",
        Tone::Muted,
        1,
        7_200,
    ),
    (
        "default",
        "rotate-access-keys-for-every-service-account",
        "2/5",
        "Running",
        Tone::Success,
        1,
        7_200,
    ),
    (
        "default",
        "rebuild-search-index-for-archived-documents",
        "3/6",
        "Running",
        Tone::Success,
        2,
        7_200,
    ),
    (
        "default",
        "email-digest-r4mvs",
        "1/1",
        "Running",
        Tone::Success,
        1,
        7_200,
    ),
    (
        "media",
        "thumbnail-generate-855c7b7795-7wq9k",
        "1/2",
        "Running",
        Tone::Success,
        1,
        7_200,
    ),
    (
        "notifications",
        "push-fanout-main-0",
        "0/2",
        "Waiting for review",
        Tone::Warning,
        0,
        1,
    ),
    (
        "notifications",
        "weekly-summary-for-every-subscribed-customer-0",
        "2/2",
        "Running",
        Tone::Success,
        1,
        192,
    ),
    (
        "reporting",
        "ledger-rollup-7f9c8d6b5-hx2lm",
        "1/1",
        "Running",
        Tone::Success,
        1,
        192,
    ),
    (
        "reporting",
        "ledger-migrate-29164320-h2m9t",
        "1/1",
        "Completed",
        Tone::Muted,
        1,
        192,
    ),
];
/// Queue, Name, Steps, Status, Attempts, Age.
const COLUMNS: usize = 6;
const ATTEMPTS: usize = 4;
const AGE: usize = 5;
/// The dragged column (Queue) and the width the person left it at.
const DRAGGED: usize = 0;
const DRAGGED_WIDTH: f32 = 224.;

/// An age as a compact duration: `5d3h`, `4h12m`, `38m`.
fn age(minutes: u64) -> SharedString {
    let (days, hours, mins) = (minutes / 1_440, minutes / 60 % 24, minutes % 60);
    match (days, hours) {
        (0, 0) => format!("{mins}m"),
        (0, _) => format!("{hours}h{mins}m"),
        _ => format!("{days}d{hours}h"),
    }
    .into()
}

fn text(job: &Job, column: usize) -> SharedString {
    match column {
        0 => job.0.into(),
        1 => job.1.into(),
        2 => job.2.into(),
        3 => job.3.into(),
        ATTEMPTS => job.5.to_string().into(),
        _ => age(job.6),
    }
}

fn compare(a: &Job, b: &Job, column: usize) -> Ordering {
    match column {
        ATTEMPTS => a.5.cmp(&b.5),
        AGE => a.6.cmp(&b.6),
        _ => text(a, column).cmp(&text(b, column)),
    }
}

/// The column the rows are sorted by, and in which direction; `None`: the list's own order.
type Sort = Option<(usize, SortDirection)>;

/// The jobs in the order asked for, with an index from id to position and the content hint of
/// each column.
struct Jobs {
    order: Vec<usize>,
    index: HashMap<SharedString, usize>,
    chars: [usize; COLUMNS],
}

fn id(job: usize) -> SharedString {
    format!("job-{job}").into()
}

impl Jobs {
    fn new(sort: Sort) -> Self {
        let mut order: Vec<usize> = (0..JOBS.len()).collect();
        if let Some((column, direction)) = sort {
            order.sort_by(|a, b| {
                let order = compare(&JOBS[*a], &JOBS[*b], column);
                match direction {
                    SortDirection::Ascending => order,
                    SortDirection::Descending => order.reverse(),
                }
            });
        }
        let index = order
            .iter()
            .enumerate()
            .map(|(row, job)| (id(*job), row))
            .collect();
        let mut chars = [0; COLUMNS];
        for (column, chars) in chars.iter_mut().enumerate() {
            *chars = JOBS
                .iter()
                .map(|job| text(job, column).chars().count())
                .max()
                .unwrap_or(0);
        }
        Self {
            order,
            index,
            chars,
        }
    }

    fn job(&self, row: usize) -> Option<&'static Job> {
        self.order.get(row).map(|job| &JOBS[*job])
    }
}

impl RowSource for Jobs {
    fn len(&self) -> usize {
        self.order.len()
    }

    fn row_id(&self, row: usize) -> SharedString {
        self.order.get(row).map(|job| id(*job)).unwrap_or_default()
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.index.get(id).copied()
    }

    fn cell(&self, row: usize, column: usize) -> SharedString {
        self.job(row)
            .map(|job| text(job, column))
            .unwrap_or_default()
    }

    fn tone(&self, row: usize, column: usize) -> Tone {
        match self.job(row) {
            Some(job) if column == 3 => job.4,
            _ => Tone::Plain,
        }
    }

    fn column_chars(&self, column: usize) -> Option<usize> {
        self.chars.get(column).copied()
    }
}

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
        column(0, "Queue", ColumnKind::Text, None),
        column(1, "Name", ColumnKind::Text, Some(280.)),
        column(2, "Steps", ColumnKind::Short, None),
        column(3, "Status", ColumnKind::Short, None),
        column(ATTEMPTS, "Attempts", ColumnKind::Number, None),
        column(AGE, "Age", ColumnKind::Age, None),
    ]
}

struct LiveTableDragged {
    table: Entity<LiveTable>,
    _events: Subscription,
}

impl Render for LiveTableDragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(self.table.clone())
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let table = cx.new(|cx| {
            let mut table = LiveTable::new(
                "Jobs",
                columns(None),
                Rc::new(Jobs::new(None)),
                EmptyState::Arriving,
                window,
                cx,
            );
            table.resize_column(DRAGGED, DRAGGED_WIDTH, cx);
            table
        });
        let _events = cx.subscribe(&table, |_, table, event: &LiveTableEvent, cx| {
            if let LiveTableEvent::SortRequested { column, direction } = event {
                let sort = direction.map(|direction| (*column, direction));
                table.update(cx, |table, cx| {
                    table.set_rows(Rc::new(Jobs::new(sort)), cx);
                    table.set_columns(columns(sort), cx);
                });
            }
        });
        LiveTableDragged { table, _events }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "live-table-dragged",
        title: "Live table, a column widened by a drag",
        subject: Subject::Template("live-table"),
        size: (1100, 640),
        source: include_str!("live_table_dragged.rs"),
        build,
    }
}
