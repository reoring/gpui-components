//! A Kit `Calendar` laid out inline: a single date with weekends disabled, and a range across
//! two months. Each calendar owns a `CalendarState`; clicking a day selects it (a range takes
//! two clicks), the arrows change month, and the line under each calendar reads the value
//! back. The dates are fixed (early 2025), never today, so every render is the same.
//!
//! `NaiveDate` is chrono's type; parsing ISO strings with `str::parse` builds one without
//! naming chrono, which the Kit does not re-export.

use gc_showcase::gpui_kit::component::calendar::{
    Calendar, CalendarEvent, CalendarState, Date, Matcher,
};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

/// Days of the week counted from Sunday, as `Matcher`'s day-of-week list expects them.
const WEEKEND: [u32; 2] = [0, 6];

struct CalendarDates {
    single: Entity<CalendarState>,
    range: Entity<CalendarState>,
}

impl CalendarDates {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut calendar = |matcher: Option<Matcher>, date: Date| {
            let state = cx.new(|cx| {
                let mut state = CalendarState::new(window, cx);
                if let Some(matcher) = matcher {
                    state = state.disabled_matcher(matcher);
                }
                state.set_date(date, window, cx);
                state
            });
            cx.subscribe(&state, |_, _, _: &CalendarEvent, cx| cx.notify())
                .detach();
            state
        };
        Self {
            single: calendar(
                Some(Matcher::from(WEEKEND.to_vec())),
                Date::Single("2025-03-14".parse().ok()),
            ),
            // January and February 2025 both span five weeks, so the two grids line up.
            range: calendar(
                None,
                Date::Range("2025-01-27".parse().ok(), "2025-02-07".parse().ok()),
            ),
        }
    }
}

/// A titled panel: the title, the calendar (it draws its own frame), then the value it holds.
fn panel(title: &'static str, calendar: Calendar, state: &Entity<CalendarState>, cx: &App) -> Div {
    let value = state
        .read(cx)
        .date()
        .format("%b %-d, %Y")
        .unwrap_or_else(|| "Pick the last day".into());
    v_flex()
        .gap_2()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(title),
        )
        .child(calendar)
        .child(div().text_sm().child(value))
}

impl Render for CalendarDates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(
            h_flex()
                .items_start()
                .gap_6()
                .child(panel(
                    "Single, weekends disabled",
                    Calendar::new(&self.single),
                    &self.single,
                    cx,
                ))
                .child(panel(
                    "Range across two months",
                    Calendar::new(&self.range).number_of_months(2),
                    &self.range,
                    cx,
                )),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| CalendarDates::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "calendar-dates",
        title: "Calendar",
        subject: Subject::Component("Calendar"),
        size: (840, 400),
        source: include_str!("calendar_dates.rs"),
        build,
    }
}
