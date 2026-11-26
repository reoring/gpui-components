//! The `list-toolbar` block while its list is still arriving and the watch connects: the counts
//! read `Loading…` and the watch is a muted dot and word. Type in the filter or pick a region:
//! the line under the bar says what the bar reported; the counts wait for the list, which in
//! this example never finishes arriving.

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

fn scope() -> Scope {
    Scope {
        label: "Region".into(),
        all: "All regions".into(),
        icon: IconName::Globe,
        values: REGIONS.map(SharedString::new_static).to_vec(),
    }
}

struct ListToolbarLoading {
    bar: Entity<ListToolbar>,
    last: Option<SharedString>,
    _events: Subscription,
}

impl ListToolbarLoading {
    fn on_event(&mut self, event: &ListToolbarEvent, cx: &mut Context<Self>) {
        let last = match event {
            ListToolbarEvent::FilterChanged(text) => format!("Filter: “{text}”"),
            ListToolbarEvent::ScopeChanged(region) => {
                format!("Region: {}", region.as_deref().unwrap_or("all"))
            }
            ListToolbarEvent::RetryRequested => "Retry".to_owned(),
        };
        self.last = Some(last.into());
        cx.notify();
    }
}

impl Render for ListToolbarLoading {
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
            bar.set_counts(
                ListCounts {
                    shown: 0,
                    total: 0,
                    complete: false,
                },
                cx,
            );
            bar.set_watch(WatchCondition::Connecting, cx);
            bar
        });
        let _events = cx.subscribe(&bar, |this: &mut ListToolbarLoading, _, event, cx| {
            this.on_event(event, cx);
        });
        ListToolbarLoading {
            bar,
            last: None,
            _events,
        }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "list-toolbar-loading",
        title: "List toolbar, loading",
        subject: Subject::Template("list-toolbar"),
        size: (1100, 120),
        source: include_str!("list_toolbar_loading.rs"),
        build,
    }
}
