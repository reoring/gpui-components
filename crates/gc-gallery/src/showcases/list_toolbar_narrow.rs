//! The `list-toolbar` block in a region 660 pixels wide (a list with a detail panel open beside
//! it), while the watch reconnects: the title, the counts and the whole watch condition stay on
//! the left; the filter has shrunk and the region select shows only its icon, its menu still
//! full width. Nothing overlaps. Type in the filter or pick a region: the counts follow.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::list_toolbar::{
    ListCounts, ListToolbar, ListToolbarEvent, Scope, WatchCondition,
};

const REGIONS: [&str; 5] = ["ap-south", "eu-central", "eu-west", "us-east", "us-west"];
const JOBS: [&str; 6] = [
    "invoice-export",
    "payout-reconcile",
    "cache-warmup",
    "report-export",
    "search-reindex",
    "thumbnail-resize",
];
const ROWS: usize = 2_310;

/// The job and the region of row `ix` of the example list.
fn row(ix: usize) -> (&'static str, &'static str) {
    (
        JOBS[ix % JOBS.len()],
        REGIONS[ix / JOBS.len() % REGIONS.len()],
    )
}

/// The rows of `region` (all of them for `None`), and those whose job contains `filter`.
fn counts(filter: &str, region: Option<&str>) -> ListCounts {
    let filter = filter.trim().to_lowercase();
    let listed = || (0..ROWS).filter(|ix| region.is_none_or(|region| row(*ix).1 == region));
    ListCounts {
        shown: listed().filter(|ix| row(*ix).0.contains(&filter)).count(),
        total: listed().count(),
        complete: true,
    }
}

fn scope() -> Scope {
    Scope {
        label: "Region".into(),
        all: "All regions".into(),
        icon: IconName::Globe,
        values: REGIONS.map(SharedString::new_static).to_vec(),
    }
}

struct ListToolbarNarrow {
    bar: Entity<ListToolbar>,
    filter: SharedString,
    region: Option<SharedString>,
    last: Option<SharedString>,
    _events: Subscription,
}

impl ListToolbarNarrow {
    fn on_event(&mut self, event: &ListToolbarEvent, cx: &mut Context<Self>) {
        let last = match event {
            ListToolbarEvent::FilterChanged(text) => {
                self.filter = text.clone();
                format!("Filter: “{text}”")
            }
            ListToolbarEvent::ScopeChanged(region) => {
                self.region = region.clone();
                format!("Region: {}", region.as_deref().unwrap_or("all"))
            }
            ListToolbarEvent::RetryRequested => "Retry".to_owned(),
        };
        self.last = Some(last.into());
        let counts = counts(&self.filter, self.region.as_deref());
        self.bar.update(cx, |bar, cx| bar.set_counts(counts, cx));
        cx.notify();
    }
}

impl Render for ListToolbarNarrow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        stage(cx).child(
            v_flex().gap_2().child(self.bar.clone()).child(
                div()
                    .h_4()
                    .text_xs()
                    .text_color(muted)
                    .children(self.last.clone()),
            ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let bar = cx.new(|cx| {
            let mut bar = ListToolbar::new("Jobs", Some(scope()), window, cx);
            bar.set_counts(counts("", None), cx);
            bar.set_watch(
                WatchCondition::Retrying {
                    attempt: 2,
                    reason: "connection reset by peer".into(),
                },
                cx,
            );
            bar
        });
        let _events = cx.subscribe(&bar, |this: &mut ListToolbarNarrow, _, event, cx| {
            this.on_event(event, cx);
        });
        ListToolbarNarrow {
            bar,
            filter: SharedString::default(),
            region: None,
            last: None,
            _events,
        }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "list-toolbar-narrow",
        title: "List toolbar, beside a detail panel",
        subject: Subject::Template("list-toolbar"),
        size: (660, 120),
        source: include_str!("list_toolbar_narrow.rs"),
        build,
    }
}
