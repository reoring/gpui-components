//! The `list-toolbar` block over a live list of workers that has no scope: no select, so the
//! filter takes the right end alone. Type in the filter: the counts follow.

use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::list_toolbar::{ListCounts, ListToolbar, ListToolbarEvent, WatchCondition};

const POOLS: [&str; 4] = ["worker-batch", "worker-eu", "worker-gpu", "worker-us"];
const ROWS: usize = 48;

/// The rows whose pool contains `filter`, of all of them.
fn counts(filter: &str) -> ListCounts {
    let filter = filter.trim().to_lowercase();
    ListCounts {
        shown: (0..ROWS)
            .filter(|ix| POOLS[ix % POOLS.len()].contains(&filter))
            .count(),
        total: ROWS,
        complete: true,
    }
}

struct ListToolbarUnscoped {
    bar: Entity<ListToolbar>,
    last: Option<SharedString>,
    _events: Subscription,
}

impl ListToolbarUnscoped {
    fn on_event(&mut self, event: &ListToolbarEvent, cx: &mut Context<Self>) {
        let last = match event {
            ListToolbarEvent::FilterChanged(text) => {
                let counts = counts(text);
                self.bar.update(cx, |bar, cx| bar.set_counts(counts, cx));
                format!("Filter: “{text}”")
            }
            ListToolbarEvent::ScopeChanged(_) => "Scope".to_owned(),
            ListToolbarEvent::RetryRequested => "Retry".to_owned(),
        };
        self.last = Some(last.into());
        cx.notify();
    }
}

impl Render for ListToolbarUnscoped {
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
            let mut bar = ListToolbar::new("Workers", None, window, cx);
            bar.set_counts(counts(""), cx);
            bar.set_watch(WatchCondition::Live, cx);
            bar
        });
        let _events = cx.subscribe(&bar, |this: &mut ListToolbarUnscoped, _, event, cx| {
            this.on_event(event, cx);
        });
        ListToolbarUnscoped {
            bar,
            last: None,
            _events,
        }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "list-toolbar-unscoped",
        title: "List toolbar, without a scope",
        subject: Subject::Template("list-toolbar"),
        size: (1100, 120),
        source: include_str!("list_toolbar_unscoped.rs"),
        build,
    }
}
