//! The `live-table` template over the jobs of every queue: a leading Queue column, the rows
//! sorted by queue (the header shows the ascending arrow), then by name. The source reports no
//! content hints, so the columns start from the widths they are described with. Click a header
//! to sort.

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

/// Queues and the tasks each one runs, two jobs per task.
const QUEUES: [(&str, [&str; 4]); 5] = [
    (
        "billing",
        ["invoice-export", "payout", "ledger-rollup", "tax-report"],
    ),
    (
        "default",
        ["cache-warmup", "email-digest", "backup", "log-rotate"],
    ),
    (
        "media",
        [
            "thumbnail",
            "video-encode",
            "image-resize",
            "audio-normalize",
        ],
    ),
    (
        "notifications",
        ["push-fanout", "sms-send", "weekly-summary", "webhook"],
    ),
    (
        "reporting",
        ["metrics-rollup", "audit-export", "usage-report", "sitemap"],
    ),
];
/// The letters a generated name suffix is drawn from.
const SUFFIX_ALPHABET: &[u8] = b"bcdfghjklmnpqrstvwxz2456789";
const PER_TASK: usize = 2;
const QUEUE: usize = 0;
const NAME: usize = 1;
const ATTEMPTS: usize = 4;
const AGE: usize = 5;

struct Job {
    id: SharedString,
    queue: SharedString,
    name: SharedString,
    steps: SharedString,
    status: SharedString,
    tone: Tone,
    attempts: u32,
    minutes: u64,
}

impl Job {
    fn cell(&self, column: usize) -> SharedString {
        match column {
            QUEUE => self.queue.clone(),
            NAME => self.name.clone(),
            2 => self.steps.clone(),
            3 => self.status.clone(),
            ATTEMPTS => self.attempts.to_string().into(),
            _ => age(self.minutes),
        }
    }
}

/// `len` letters of the suffix alphabet, drawn from `seed` by a linear congruential step.
fn suffix(seed: u64, len: usize) -> String {
    let base = SUFFIX_ALPHABET.len() as u64;
    let mut state = seed;
    (0..len)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            SUFFIX_ALPHABET[((state >> 33) % base) as usize] as char
        })
        .collect()
}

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

/// Job `copy` of task `task` (the `slot`-th task overall) in `queue`.
fn job(queue: &str, task: &str, slot: usize, copy: usize) -> Job {
    let ix = slot * PER_TASK + copy;
    let n = ix as u64;
    let (steps, status, tone, attempts) = match ix {
        _ if ix % 13 == 7 => ("1/3", "Failed", Tone::Danger, 3 + n % 4),
        _ if ix % 10 == 5 => ("0/2", "Waiting for review", Tone::Warning, 0),
        _ => ("2/3", "Running", Tone::Success, 1 + n * 5 % 7 / 4),
    };
    Job {
        id: format!("job-{ix}").into(),
        queue: queue.to_owned().into(),
        name: format!(
            "{task}-{}-{}",
            suffix(slot as u64 * 3_331, 8),
            suffix(n * 2_654_435_761, 5)
        )
        .into(),
        steps: steps.into(),
        status: status.into(),
        tone,
        attempts: attempts as u32,
        minutes: n * 6_271 % 30_000 + 11,
    }
}

/// The column the rows are sorted by, and in which direction; `None`: the queues' own order.
type Sort = Option<(usize, SortDirection)>;

/// Every job in the order asked for, with an index from id to position.
struct Jobs {
    rows: Vec<Job>,
    index: HashMap<SharedString, usize>,
}

impl Jobs {
    fn new(sort: Sort) -> Self {
        let mut rows: Vec<Job> = QUEUES
            .iter()
            .flat_map(|(queue, tasks)| tasks.iter().map(move |task| (*queue, *task)))
            .enumerate()
            .flat_map(|(slot, (queue, task))| {
                (0..PER_TASK).map(move |copy| job(queue, task, slot, copy))
            })
            .collect();
        if let Some((column, direction)) = sort {
            rows.sort_by(|a, b| {
                let order = match column {
                    // A queue's jobs stay in name order.
                    QUEUE => (&a.queue, &a.name).cmp(&(&b.queue, &b.name)),
                    ATTEMPTS => a.attempts.cmp(&b.attempts),
                    AGE => a.minutes.cmp(&b.minutes),
                    _ => a.cell(column).cmp(&b.cell(column)),
                };
                match direction {
                    SortDirection::Ascending => order,
                    SortDirection::Descending => order.reverse(),
                }
            });
        }
        let index = rows
            .iter()
            .enumerate()
            .map(|(ix, job)| (job.id.clone(), ix))
            .collect();
        Self { rows, index }
    }
}

impl RowSource for Jobs {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn row_id(&self, row: usize) -> SharedString {
        self.rows
            .get(row)
            .map(|job| job.id.clone())
            .unwrap_or_default()
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.index.get(id).copied()
    }

    fn cell(&self, row: usize, column: usize) -> SharedString {
        self.rows
            .get(row)
            .map(|job| job.cell(column))
            .unwrap_or_default()
    }

    fn tone(&self, row: usize, column: usize) -> Tone {
        match self.rows.get(row) {
            Some(job) if column == 3 => job.tone,
            _ => Tone::Plain,
        }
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
        column(QUEUE, "Queue", ColumnKind::Text, None),
        column(NAME, "Name", ColumnKind::Text, Some(280.)),
        column(2, "Steps", ColumnKind::Short, None),
        column(3, "Status", ColumnKind::Short, Some(170.)),
        column(ATTEMPTS, "Attempts", ColumnKind::Number, None),
        column(AGE, "Age", ColumnKind::Age, None),
    ]
}

struct LiveTableEveryQueue {
    table: Entity<LiveTable>,
    _events: Subscription,
}

impl Render for LiveTableEveryQueue {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(self.table.clone())
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let sort = Some((QUEUE, SortDirection::Ascending));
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
        LiveTableEveryQueue { table, _events }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "live-table-every-queue",
        title: "Live table, every queue",
        subject: Subject::Template("live-table"),
        size: (1100, 640),
        source: include_str!("live_table_every_queue.rs"),
        build,
    }
}
