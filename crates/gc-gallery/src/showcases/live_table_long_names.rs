//! The `live-table` template over jobs whose names run long: Queue, then Name, Steps, Status,
//! Attempts as text (`3 (5m ago)`), and Age. The table fills the main region of a window; its
//! columns fit that width, with long names cut short by an ellipsis (point at one: the whole
//! name shows in a tooltip) and the Age column whole at the right edge. The source reports
//! content hints, so Steps, Status and Attempts are as wide as their text. Click a header to
//! sort.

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
    &'static str,
    u64,
);

const JOBS: [Job; 14] = [
    (
        "billing",
        "invoice-export-for-enterprise-customers-6d8c9f7b5d-q8m7r",
        "2/3",
        "Running",
        Tone::Success,
        "3 (5m ago)",
        3_124,
    ),
    (
        "billing",
        "invoice-export-for-enterprise-customers-6d8c9f7b5d-x2k4p",
        "1/3",
        "Failed",
        Tone::Danger,
        "12 (48s ago)",
        3_124,
    ),
    (
        "billing",
        "payout-reconcile-589f44dc88-cnmcx",
        "1/1",
        "Running",
        Tone::Success,
        "1",
        7_200,
    ),
    (
        "default",
        "cache-warmup-589f44dc88-k2xzp",
        "1/1",
        "Running",
        Tone::Success,
        "1",
        7_200,
    ),
    (
        "default",
        "nightly-backup-of-the-primary-database-to-cold-storage",
        "4/4",
        "Completed",
        Tone::Muted,
        "1",
        7_200,
    ),
    (
        "default",
        "rotate-access-keys-for-every-service-account-in-the-organisation",
        "2/5",
        "Running",
        Tone::Success,
        "2 (4d23h ago)",
        7_200,
    ),
    (
        "default",
        "email-digest-r4mvs",
        "1/1",
        "Running",
        Tone::Success,
        "1",
        7_200,
    ),
    (
        "media",
        "transcode-uploaded-videos-to-every-delivery-format-855c7b7795-7wq9k",
        "1/2",
        "Running",
        Tone::Success,
        "1",
        7_200,
    ),
    (
        "media",
        "thumbnail-generate-855c7b7795-q4wzk",
        "2/2",
        "Running",
        Tone::Success,
        "1",
        7_200,
    ),
    (
        "notifications",
        "push-fanout-main-0",
        "0/2",
        "Queued",
        Tone::Warning,
        "0",
        1,
    ),
    (
        "notifications",
        "weekly-summary-for-every-subscribed-customer-in-every-region-0",
        "2/2",
        "Running",
        Tone::Success,
        "1",
        192,
    ),
    (
        "reporting",
        "ledger-rollup-7f9c8d6b5-hx2lm",
        "1/1",
        "Running",
        Tone::Success,
        "1",
        192,
    ),
    (
        "reporting",
        "ledger-migrate-29164320-h2m9t",
        "1/1",
        "Completed",
        Tone::Muted,
        "1",
        192,
    ),
    (
        "search-indexing",
        "rebuild-search-index-for-archived-documents-29164320-p7v2c",
        "3/6",
        "Running",
        Tone::Success,
        "2 (3h ago)",
        192,
    ),
];
/// Queue, Name, Steps, Status, Attempts, Age.
const COLUMNS: usize = 6;
const ATTEMPTS: usize = 4;
const AGE: usize = 5;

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
        ATTEMPTS => job.5.into(),
        _ => age(job.6),
    }
}

/// The count an attempts text opens with: `12` of `12 (48s ago)`.
fn count(attempts: &str) -> u32 {
    attempts
        .split(' ')
        .next()
        .and_then(|count| count.parse().ok())
        .unwrap_or(0)
}

fn compare(a: &Job, b: &Job, column: usize) -> Ordering {
    match column {
        ATTEMPTS => count(a.5).cmp(&count(b.5)),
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
        column(ATTEMPTS, "Attempts", ColumnKind::Short, None),
        column(AGE, "Age", ColumnKind::Age, None),
    ]
}

struct LiveTableLongNames {
    table: Entity<LiveTable>,
    _events: Subscription,
}

impl Render for LiveTableLongNames {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(self.table.clone())
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let table = cx.new(|cx| {
            LiveTable::new(
                "Jobs",
                columns(None),
                Rc::new(Jobs::new(None)),
                EmptyState::Arriving,
                window,
                cx,
            )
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
        LiveTableLongNames { table, _events }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "live-table-long-names",
        title: "Live table, long names",
        subject: Subject::Template("live-table"),
        size: (1037, 690),
        source: include_str!("live_table_long_names.rs"),
        build,
    }
}
