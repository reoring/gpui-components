//! The `live-table` template over 100,000 jobs, scrolled to the middle with one job selected.
//! The rows come from an arithmetic [`RowSource`]: every cell is computed from its job and the
//! source's generation, so nothing is stored per row but its place in the order, and the table
//! draws only what is in view. Next snapshot hands the table a new source of the same size, one
//! generation on (attempts and ages grow, a few jobs change status), as live data does: the view
//! stays where it is and the selection follows its job. A header click sorts the 100,000 jobs.

use std::rc::Rc;

use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::live_table::{
    ColumnKind, ColumnSpec, EmptyState, LiveTable, LiveTableEvent, RowSource, SortDirection, Tone,
    ToneMark,
};

const ROWS: usize = 100_000;
const MIDDLE: usize = ROWS / 2;
const SELECTED: usize = MIDDLE + 4;
/// In name order, so that job `n` comes before job `n + 1` by name.
const TASKS: [&str; 16] = [
    "audit-export",
    "backup",
    "billing-sync",
    "cache-warmup",
    "email-digest",
    "feed-refresh",
    "image-resize",
    "invoice-export",
    "log-rotate",
    "metrics-rollup",
    "payout",
    "report-build",
    "search-index",
    "sitemap",
    "thumbnail",
    "video-encode",
];
const PER_TASK: usize = ROWS / TASKS.len();
const ID_PREFIX: &str = "job-";
const NAME: usize = 0;
const STEPS: usize = 1;
const STATUS: usize = 2;
const ATTEMPTS: usize = 3;
/// The content hint of each column, for every generation: the longest task and six digits,
/// `2/3`, `Completed`, one digit, and ages up to `27d18h`.
const CONTENT_CHARS: [usize; 5] = [21, 3, 9, 1, 6];

/// The column the rows are sorted by, and in which direction; `None`: job order.
type Sort = Option<(usize, SortDirection)>;

/// Steps, status and tone of job `job` in generation `generation`: a few percent of the jobs
/// failing or queued.
fn status(job: usize, generation: u64) -> (&'static str, &'static str, Tone) {
    match (job as u64 * 2_654_435_761 + generation * 40_503) % 100 {
        0..=2 => ("1/3", "Failed", Tone::Danger),
        3..=6 => ("0/3", "Queued", Tone::Warning),
        7 => ("3/3", "Completed", Tone::Muted),
        _ => ("2/3", "Running", Tone::Success),
    }
}

fn attempts(job: usize, generation: u64) -> u64 {
    (job as u64 * 31 + generation) % 23 / 16 + 1
}

fn minutes(job: usize, generation: u64) -> u64 {
    job as u64 * 13 % 40_000 + generation + 1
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

/// 100,000 jobs of one generation in the order asked for: `order[row]` is the job at `row`,
/// `position[job]` the row of `job`. Four bytes a row each; every cell is computed.
struct Synthetic {
    generation: u64,
    order: Vec<u32>,
    position: Vec<u32>,
}

impl Synthetic {
    fn new(generation: u64, sort: Sort) -> Self {
        let mut order: Vec<u32> = (0..ROWS as u32).collect();
        if let Some((column, direction)) = sort {
            // Text columns order by their text, the others by their number.
            let key = |job: u32| {
                let job = job as usize;
                match column {
                    NAME => (job as u64, ""),
                    STEPS => (0, status(job, generation).0),
                    STATUS => (0, status(job, generation).1),
                    ATTEMPTS => (attempts(job, generation), ""),
                    _ => (minutes(job, generation), ""),
                }
            };
            // Stable: equal keys keep job order in both directions.
            order.sort_by(|a, b| match direction {
                SortDirection::Ascending => key(*a).cmp(&key(*b)),
                SortDirection::Descending => key(*b).cmp(&key(*a)),
            });
        }
        let mut position = vec![0; ROWS];
        for (row, job) in order.iter().enumerate() {
            position[*job as usize] = row as u32;
        }
        Self {
            generation,
            order,
            position,
        }
    }

    fn job(&self, row: usize) -> usize {
        self.order.get(row).map_or(0, |job| *job as usize)
    }
}

impl RowSource for Synthetic {
    fn len(&self) -> usize {
        self.order.len()
    }

    fn row_id(&self, row: usize) -> SharedString {
        format!("{ID_PREFIX}{}", self.job(row)).into()
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        let job: usize = id.strip_prefix(ID_PREFIX)?.parse().ok()?;
        self.position.get(job).map(|row| *row as usize)
    }

    fn cell(&self, row: usize, column: usize) -> SharedString {
        let job = self.job(row);
        match column {
            NAME => format!(
                "{}-{:06}",
                TASKS[(job / PER_TASK).min(TASKS.len() - 1)],
                job
            )
            .into(),
            STEPS => status(job, self.generation).0.into(),
            STATUS => status(job, self.generation).1.into(),
            ATTEMPTS => attempts(job, self.generation).to_string().into(),
            _ => age(minutes(job, self.generation)),
        }
    }

    fn tone(&self, row: usize, column: usize) -> Tone {
        if column == STATUS {
            status(self.job(row), self.generation).2
        } else {
            Tone::Plain
        }
    }

    /// Known from the arithmetic.
    fn column_chars(&self, column: usize) -> Option<usize> {
        CONTENT_CHARS.get(column).copied()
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
        column(NAME, "Name", ColumnKind::Text, Some(280.)),
        column(STEPS, "Steps", ColumnKind::Short, None),
        column(STATUS, "Status", ColumnKind::Short, None),
        column(ATTEMPTS, "Attempts", ColumnKind::Number, None),
        column(4, "Age", ColumnKind::Age, None),
    ]
}

struct LiveTable100k {
    table: Entity<LiveTable>,
    generation: u64,
    sort: Sort,
    _events: Subscription,
}

impl LiveTable100k {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let sort = Some((NAME, SortDirection::Ascending));
        let rows = Synthetic::new(0, sort);
        let selected = rows.row_id(SELECTED);
        let table = cx.new(|cx| {
            let mut table = LiveTable::new(
                "Jobs",
                columns(sort),
                Rc::new(rows),
                EmptyState::Arriving,
                window,
                cx,
            );
            table.select(Some(selected), cx);
            table.scroll_to_row(MIDDLE, cx);
            table
        });
        let _events = cx.subscribe(&table, |this, _, event: &LiveTableEvent, cx| {
            if let LiveTableEvent::SortRequested { column, direction } = event {
                this.sort = direction.map(|direction| (*column, direction));
                this.replace(this.generation, cx);
            }
        });
        Self {
            table,
            generation: 0,
            sort,
            _events,
        }
    }

    /// Hands the table the rows of `generation` in the current order.
    fn replace(&mut self, generation: u64, cx: &mut Context<Self>) {
        self.generation = generation;
        let (rows, sort) = (Synthetic::new(generation, self.sort), self.sort);
        self.table.update(cx, |table, cx| {
            table.set_rows(Rc::new(rows), cx);
            table.set_columns(columns(sort), cx);
        });
        cx.notify();
    }
}

impl Render for LiveTable100k {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let snapshot: SharedString =
            format!("100,000 jobs · snapshot {}", self.generation + 1).into();
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_3()
                .child(
                    h_flex()
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(snapshot),
                        )
                        .child(
                            Button::new("next-snapshot")
                                .outline()
                                .small()
                                .label("Next snapshot")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.replace(this.generation + 1, cx);
                                })),
                        ),
                )
                .child(div().flex_1().min_h_0().child(self.table.clone())),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| LiveTable100k::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "live-table-100k",
        title: "Live table, 100,000 rows",
        subject: Subject::Template("live-table"),
        size: (1100, 640),
        source: include_str!("live_table_100k.rs"),
        build,
    }
}
