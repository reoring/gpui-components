//! The `live-table` template over jobs in every state a queue meets in a day: running, queued,
//! waiting for review, retrying, failed, timed out, completed, cancelled and cancelling, with
//! attempts from none to over a hundred, two columns carrying tones. Running, queued and waiting
//! jobs carry only a dot; failing ones a dot and text in the theme's danger colour, so `Failed`
//! stands out without a badge; finished and cancelling ones only mute their text. Attempts have
//! rules of their own: a warning dot from three, danger text from ten. Column widths follow the
//! content hints. Click a header to sort.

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

/// Name, steps, status, its tone, attempts and age in minutes of each job, in name order.
type Job = (
    &'static str,
    &'static str,
    &'static str,
    Tone,
    &'static str,
    u64,
);

const JOBS: [Job; 16] = [
    (
        "audit-export-7c9d8f6b4-x2kqp",
        "3/3",
        "Running",
        Tone::Success,
        "1",
        7_384,
    ),
    (
        "backup-primary-6f5d7c8b9-m4wzr",
        "0/2",
        "Queued",
        Tone::Warning,
        "0",
        2,
    ),
    (
        "billing-sync-5b8c7d9f6-k7nlt",
        "1/2",
        "Failed",
        Tone::Danger,
        "112 (30s ago)",
        2_895,
    ),
    (
        "cache-warmup-8d7f6c5b4-p2xvh",
        "2/2",
        "Running",
        Tone::Success,
        "4 (2h ago)",
        4_329,
    ),
    (
        "email-digest-29164320-h2m9t",
        "1/1",
        "Completed",
        Tone::Muted,
        "1",
        192,
    ),
    (
        "email-digest-29164380-q8n4c",
        "0/1",
        "Timed out",
        Tone::Danger,
        "2 (1m ago)",
        6,
    ),
    (
        "image-resize-6c5b4d8f7-r9kzq",
        "1/2",
        "Waiting for review",
        Tone::Warning,
        "1",
        95,
    ),
    (
        "invoice-export-7f9c8d6b5-hx2lm",
        "1/1",
        "Running",
        Tone::Success,
        "12 (3m ago)",
        4_312,
    ),
    (
        "invoice-export-7f9c8d6b5-w5jtn",
        "0/1",
        "Retrying",
        Tone::Warning,
        "3 (40s ago)",
        1,
    ),
    (
        "ledger-migrate-29163880-x7v2c",
        "1/1",
        "Cancelled",
        Tone::Muted,
        "0",
        1_464,
    ),
    (
        "metrics-rollup-0",
        "2/2",
        "Running",
        Tone::Success,
        "0",
        20_175,
    ),
    (
        "payout-reconcile-9b8c7d6f5-j3hzw",
        "1/1",
        "Running",
        Tone::Success,
        "6 (5d ago)",
        18_090,
    ),
    (
        "report-build-5d4c8b7f6-n2kxl",
        "0/1",
        "Failed",
        Tone::Danger,
        "1",
        14,
    ),
    (
        "search-index-6b5c4d7f8-z8pqr",
        "2/2",
        "Running",
        Tone::Success,
        "0",
        20_175,
    ),
    (
        "sitemap-5f7c9b8d6-hk2lp",
        "1/2",
        "Cancelling",
        Tone::Muted,
        "0",
        2_891,
    ),
    (
        "video-encode-4c8b7f6d5-q5wzt",
        "0/1",
        "Queued",
        Tone::Warning,
        "0",
        1,
    ),
];
/// Name, Steps, Status, Attempts, Age.
const COLUMNS: usize = 5;
const STATUS: usize = 2;
const ATTEMPTS: usize = 3;
const AGE: usize = 4;
/// Attempts from which the Attempts cell warns, and from which it reads as a failure.
const MANY_ATTEMPTS: u32 = 3;
const FAILING_ATTEMPTS: u32 = 10;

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
        STATUS => job.2.into(),
        ATTEMPTS => job.4.into(),
        _ => age(job.5),
    }
}

/// The count an attempts text opens with: `112` of `112 (30s ago)`.
fn count(attempts: &str) -> u32 {
    attempts
        .split(' ')
        .next()
        .and_then(|count| count.parse().ok())
        .unwrap_or(0)
}

fn compare(a: &Job, b: &Job, column: usize) -> Ordering {
    match column {
        ATTEMPTS => count(a.4).cmp(&count(b.4)),
        AGE => a.5.cmp(&b.5),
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
        let Some(job) = self.job(row) else {
            return Tone::Plain;
        };
        match column {
            STATUS => job.3,
            ATTEMPTS if count(job.4) >= FAILING_ATTEMPTS => Tone::Danger,
            ATTEMPTS if count(job.4) >= MANY_ATTEMPTS => Tone::Warning,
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
        column(0, "Name", ColumnKind::Text, Some(280.)),
        column(1, "Steps", ColumnKind::Short, None),
        column(STATUS, "Status", ColumnKind::Short, None),
        column(ATTEMPTS, "Attempts", ColumnKind::Short, None),
        column(AGE, "Age", ColumnKind::Age, None),
    ]
}

struct LiveTableTones {
    table: Entity<LiveTable>,
    _events: Subscription,
}

impl Render for LiveTableTones {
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
                Rc::new(Jobs::new(sort)),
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
        LiveTableTones { table, _events }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "live-table-tones",
        title: "Live table, every status",
        subject: Subject::Template("live-table"),
        size: (1100, 640),
        source: include_str!("live_table_tones.rs"),
        build,
    }
}
