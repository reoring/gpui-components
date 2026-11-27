//! The `live-table` template in the region a window leaves beside an open detail panel (660 px),
//! described without widths, with content hints from the snapshot and none for ages, and Name
//! marked as the column read first. Its natural widths need more room than there is: Queue gives
//! the difference back and cuts its text with an ellipsis, while Name, the primary column, stays
//! whole, and Steps, Status, Attempts and Age stay whole and visible, Age at the right edge.
//! Attempts carry a tone of their own: a warning from three, a failure from ten. Click a header
//! to sort.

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

const JOBS: [Job; 18] = [
    (
        "billing",
        "sync-000000",
        "1/1",
        "Running",
        Tone::Success,
        "1 (5m ago)",
        1_140,
    ),
    (
        "billing",
        "sync-000008",
        "0/1",
        "Queued",
        Tone::Warning,
        "0",
        1_140,
    ),
    (
        "billing",
        "sync-000016",
        "0/1",
        "Failed",
        Tone::Danger,
        "13 (5m ago)",
        1_140,
    ),
    (
        "billing",
        "sync-000024",
        "1/1",
        "Completed",
        Tone::Muted,
        "1 (5m ago)",
        1_140,
    ),
    (
        "notifications",
        "sync-000003",
        "1/1",
        "Completed",
        Tone::Muted,
        "0",
        1_140,
    ),
    (
        "notifications",
        "sync-000011",
        "0/1",
        "Timed out",
        Tone::Danger,
        "2 (5m ago)",
        1_140,
    ),
    (
        "notifications",
        "sync-000019",
        "1/2",
        "Cancelled",
        Tone::Muted,
        "10 (5m ago)",
        1_140,
    ),
    (
        "notifications",
        "sync-000027",
        "2/2",
        "Running",
        Tone::Success,
        "4 (5m ago)",
        1_140,
    ),
    (
        "reporting",
        "sync-000002",
        "0/1",
        "Failed",
        Tone::Danger,
        "13 (5m ago)",
        1_140,
    ),
    (
        "reporting",
        "sync-000010",
        "1/1",
        "Completed",
        Tone::Muted,
        "1 (5m ago)",
        1_140,
    ),
    (
        "reporting",
        "sync-000018",
        "0/1",
        "Timed out",
        Tone::Danger,
        "2 (5m ago)",
        1_140,
    ),
    (
        "reporting",
        "sync-000026",
        "1/1",
        "Running",
        Tone::Success,
        "0",
        1_140,
    ),
    (
        "search-indexing",
        "sync-000001",
        "1/1",
        "Running",
        Tone::Success,
        "0",
        1_140,
    ),
    (
        "search-indexing",
        "sync-000009",
        "0/1",
        "Queued",
        Tone::Warning,
        "0",
        1_140,
    ),
    (
        "search-indexing",
        "sync-000017",
        "1/1",
        "Running",
        Tone::Success,
        "3 (5m ago)",
        1_140,
    ),
    (
        "search-indexing",
        "sync-000025",
        "1/1",
        "Running",
        Tone::Success,
        "0",
        1_140,
    ),
    (
        "search-indexing",
        "sync-000033",
        "0/1",
        "Failed",
        Tone::Danger,
        "21 (5m ago)",
        1_140,
    ),
    (
        "search-indexing",
        "sync-000041",
        "1/1",
        "Running",
        Tone::Success,
        "1 (5m ago)",
        1_140,
    ),
];
/// Queue, Name, Steps, Status, Attempts, Age.
const COLUMNS: usize = 6;
const ATTEMPTS: usize = 4;
const AGE: usize = 5;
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
        let Some(job) = self.job(row) else {
            return Tone::Plain;
        };
        match column {
            3 => job.4,
            ATTEMPTS if count(job.5) >= FAILING_ATTEMPTS => Tone::Danger,
            ATTEMPTS if count(job.5) >= MANY_ATTEMPTS => Tone::Warning,
            _ => Tone::Plain,
        }
    }

    /// Measured for every column but Age.
    fn column_chars(&self, column: usize) -> Option<usize> {
        (column != AGE).then(|| self.chars[column])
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
        column(1, "Name", ColumnKind::Text, None),
        column(2, "Steps", ColumnKind::Short, None),
        column(3, "Status", ColumnKind::Short, None),
        column(ATTEMPTS, "Attempts", ColumnKind::Short, None),
        column(AGE, "Age", ColumnKind::Age, None),
    ]
}

struct LiveTableBesidePanel {
    table: Entity<LiveTable>,
    _events: Subscription,
}

impl Render for LiveTableBesidePanel {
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
        LiveTableBesidePanel { table, _events }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "live-table-beside-panel",
        title: "Live table, beside a detail panel",
        subject: Subject::Template("live-table"),
        size: (660, 640),
        source: include_str!("live_table_beside_panel.rs"),
        build,
    }
}
