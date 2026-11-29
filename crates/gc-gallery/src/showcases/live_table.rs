//! The `live-table` template over forty jobs of one queue, sorted by name (the header shows the
//! ascending arrow), with the fourth job selected. The Status column carries a status dot, and
//! the columns follow the content hints the source reports: Steps and Attempts stay narrow.
//! Click a header: this example sorts the jobs as asked and hands the table the sorted rows and
//! columns. The line under the table names the selected job; Escape clears the selection. Enter
//! on the selected job, or a double click on a job, activates it: the line then also names the
//! job last opened, where an application would open the job's page.

use std::collections::HashMap;
use std::rc::Rc;

use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::live_table::{
    ColumnKind, ColumnSpec, EmptyState, LiveTable, LiveTableEvent, RowSource, SortDirection, Tone,
    ToneMark,
};

const TASKS: [&str; 8] = [
    "backup",
    "billing-sync",
    "cache-warmup",
    "email-digest",
    "image-resize",
    "invoice-export",
    "report-build",
    "search-index",
];
/// The letters a generated name suffix is drawn from.
const SUFFIX_ALPHABET: &[u8] = b"bcdfghjklmnpqrstvwxz2456789";
const JOB_COUNT: usize = 40;
/// Name, Steps, Status, Attempts, Age.
const COLUMNS: usize = 5;
const NAME: usize = 0;
const ATTEMPTS: usize = 3;
const AGE: usize = 4;
/// The position selected at first, in name order.
const SELECTED: usize = 3;
const ID_PREFIX: &str = "job-";

struct Job {
    id: SharedString,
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
            0 => self.name.clone(),
            1 => self.steps.clone(),
            2 => self.status.clone(),
            3 => self.attempts.to_string().into(),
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

/// Job `ix` of the queue, in the order the queue holds them.
fn job(ix: usize) -> Job {
    let n = ix as u64;
    let task = TASKS[ix % TASKS.len()];
    let (steps, status, tone, attempts) = match ix {
        _ if ix % 13 == 6 => ("1/4", "Failed", Tone::Danger, 3 + n % 3),
        _ if ix % 9 == 4 => ("0/2", "Queued", Tone::Warning, 0),
        _ if ix % 11 == 10 => ("3/3", "Completed", Tone::Muted, 1),
        _ => ("2/3", "Running", Tone::Success, 1 + n * 7 % 5 / 3),
    };
    Job {
        id: format!("{ID_PREFIX}{ix}").into(),
        name: format!(
            "{task}-{}-{}",
            suffix(ix as u64 % 8 * 977, 8),
            suffix(n * 2_654_435_761, 5)
        )
        .into(),
        steps: steps.into(),
        status: status.into(),
        tone,
        attempts: attempts as u32,
        minutes: n * 7_919 % 20_000 + 3,
    }
}

/// The job a row id names.
fn job_by_id(id: &str) -> Option<Job> {
    let ix: usize = id.strip_prefix(ID_PREFIX)?.parse().ok()?;
    (ix < JOB_COUNT).then(|| job(ix))
}

/// The column the rows are sorted by, and in which direction; `None`: the queue's own order.
type Sort = Option<(usize, SortDirection)>;

/// The jobs in the order asked for, with an index from id to position and the content hint of
/// each column, measured once as an application does when it builds a snapshot.
struct Jobs {
    rows: Vec<Job>,
    index: HashMap<SharedString, usize>,
    chars: [usize; COLUMNS],
}

impl Jobs {
    fn new(sort: Sort) -> Self {
        let mut rows: Vec<Job> = (0..JOB_COUNT).map(job).collect();
        if let Some((column, direction)) = sort {
            rows.sort_by(|a, b| {
                let order = match column {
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
        let mut chars = [0; COLUMNS];
        for (column, chars) in chars.iter_mut().enumerate() {
            *chars = rows
                .iter()
                .map(|job| job.cell(column).chars().count())
                .max()
                .unwrap_or(0);
        }
        Self { rows, index, chars }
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
            Some(job) if column == 2 => job.tone,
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
        column(2, "Status", ColumnKind::Short, None),
        column(3, "Attempts", ColumnKind::Number, None),
        column(4, "Age", ColumnKind::Age, None),
    ]
}

struct LiveTableDemo {
    table: Entity<LiveTable>,
    selected: Option<SharedString>,
    /// The job last activated (Enter or a double click).
    opened: Option<SharedString>,
    _events: Subscription,
}

impl LiveTableDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let sort = Some((NAME, SortDirection::Ascending));
        let jobs = Jobs::new(sort);
        let selected = jobs.row_id(SELECTED);
        let table = cx.new(|cx| {
            let mut table = LiveTable::new(
                "Jobs",
                columns(sort),
                Rc::new(jobs),
                EmptyState::Arriving,
                window,
                cx,
            );
            table.select(Some(selected.clone()), cx);
            table
        });
        let _events = cx.subscribe(&table, |this, table, event: &LiveTableEvent, cx| {
            match event {
                LiveTableEvent::SortRequested { column, direction } => {
                    let sort = direction.map(|direction| (*column, direction));
                    table.update(cx, |table, cx| {
                        table.set_rows(Rc::new(Jobs::new(sort)), cx);
                        table.set_columns(columns(sort), cx);
                    });
                }
                LiveTableEvent::RowSelected { id } => this.selected = Some(id.clone()),
                LiveTableEvent::SelectionCleared => this.selected = None,
                LiveTableEvent::RowActivated { id } => this.opened = Some(id.clone()),
                // The jobs have no link cells.
                LiveTableEvent::LinkActivated { .. } => {}
            }
            cx.notify();
        });
        Self {
            table,
            selected: Some(selected),
            opened: None,
            _events,
        }
    }
}

impl Render for LiveTableDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut caption = match self.selected.as_deref().and_then(job_by_id) {
            Some(job) => format!("Selected: {}", job.name),
            None => "No job selected".to_owned(),
        };
        if let Some(job) = self.opened.as_deref().and_then(job_by_id) {
            caption.push_str(&format!(" · Opened: {}", job.name));
        }
        let caption = SharedString::from(caption);
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_2()
                .child(div().flex_1().min_h_0().child(self.table.clone()))
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(caption),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| LiveTableDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "live-table",
        title: "Live table",
        subject: Subject::Template("live-table"),
        size: (1100, 640),
        source: include_str!("live_table.rs"),
        build,
    }
}
