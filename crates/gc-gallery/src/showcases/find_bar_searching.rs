//! Usage example of the `find-bar` template when the application searches: the bar is given no
//! text, only reports the query, and counts what the application reports. It opens while the
//! application's search still runs, so the counter says so and the previous / next buttons are
//! disabled. The controls stand in for the search finishing: Report 17 matches makes the first
//! current, and from then on Enter, Shift+Enter or the buttons ask the application to step, which
//! moves its current match and reports again; Report none reads as no results; Search again
//! starts over. The line under the bar says what the application heard.

use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, ClickEvent, Context, Entity, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::find_bar::{FindBar, FindBarEvent, FindStep, Found};

const QUERY: &str = "timeout";
const TOTAL: usize = 17;

struct SearchingDemo {
    bar: Entity<FindBar>,
    /// The application's last report; `None` while it searches.
    found: Option<Found>,
    last: SharedString,
    _events: [Subscription; 2],
}

impl SearchingDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let bar = cx.new(|cx| {
            let mut bar = FindBar::new(window, cx);
            // The application searches, from the start.
            bar.set_found(None, cx);
            bar.set_query(QUERY, window, cx);
            bar
        });
        let events = [
            cx.subscribe(&bar, |this: &mut Self, _, event: &FindBarEvent, cx| {
                match event {
                    FindBarEvent::QueryChanged { query, .. } => {
                        this.found = None;
                        this.last = format!("Searching for {query:?}").into();
                    }
                    FindBarEvent::Closed => this.last = "Closed".into(),
                    FindBarEvent::Stepped(_) => {}
                }
                cx.notify();
            }),
            cx.subscribe(&bar, |this: &mut Self, _, step: &FindStep, cx| {
                this.step(*step, cx);
            }),
        ];
        Self {
            bar,
            found: None,
            last: format!("Searching for {QUERY:?}").into(),
            _events: events,
        }
    }

    fn report(&mut self, found: Option<Found>, said: &str, cx: &mut Context<Self>) {
        self.found = found;
        self.bar.update(cx, |bar, cx| bar.set_found(found, cx));
        self.last = said.to_owned().into();
        cx.notify();
    }

    fn step(&mut self, step: FindStep, cx: &mut Context<Self>) {
        let Some(Found {
            current: Some(current),
            total,
        }) = self.found
        else {
            return;
        };
        let next = match step {
            FindStep::Next => (current + 1) % total,
            FindStep::Previous => (current + total - 1) % total,
        };
        let found = Found {
            current: Some(next),
            total,
        };
        self.report(
            Some(found),
            &format!("{step:?} asked: match {} is current", next + 1),
            cx,
        );
    }
}

impl Render for SearchingDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let control =
            |id: &'static str, label: &'static str| Button::new(id).outline().small().label(label);
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_2()
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            control("report-found", "Report 17 matches").on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    let found = Found {
                                        current: Some(0),
                                        total: TOTAL,
                                    };
                                    this.report(Some(found), "Reported 17 matches", cx);
                                },
                            )),
                        )
                        .child(control("report-none", "Report none").on_click(cx.listener(
                            |this, _: &ClickEvent, _, cx| {
                                this.report(Some(Found::default()), "Reported no matches", cx);
                            },
                        )))
                        .child(
                            control("search-again", "Search again").on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| {
                                    this.report(None, "Searching again", cx);
                                },
                            )),
                        ),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_h_0()
                        .border_1()
                        .border_color(theme.border)
                        .overflow_hidden()
                        .child(self.bar.clone())
                        .child(
                            div()
                                .flex_1()
                                .p_4()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child("The application's lines, searched off the UI thread."),
                        ),
                )
                .child(
                    div()
                        .h_4()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(self.last.clone()),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| SearchingDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "find-bar-searching",
        title: "Find bar, the application searching",
        subject: Subject::Template("find-bar"),
        size: (720, 300),
        source: include_str!("find_bar_searching.rs"),
        build,
    }
}
