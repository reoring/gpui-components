//! A Kit `DatePicker`: a single date, a date range, a date with a time of day, an empty picker
//! with a placeholder and a clear button, and a disabled picker. Each picker owns a
//! `DatePickerState`; clicking one opens its calendar, and the column on the right reads the
//! value back. The dates are fixed (March 2025), never today, so every render is the same.
//!
//! `NaiveDate` and `NaiveDateTime` are chrono's types; parsing ISO strings with `str::parse`
//! builds them without naming chrono, which the Kit does not re-export.

use gc_showcase::gpui_kit::component::calendar::Date;
use gc_showcase::gpui_kit::component::date_picker::{
    DatePicker, DatePickerEvent, DatePickerState, DateTime,
};
use gc_showcase::gpui_kit::component::time_field::TimePrecision;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

struct DatePickerStates {
    single: Entity<DatePickerState>,
    range: Entity<DatePickerState>,
    timed: Entity<DatePickerState>,
    empty: Entity<DatePickerState>,
    disabled: Entity<DatePickerState>,
}

impl DatePickerStates {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut picker = |range: bool, date: Date| {
            let state = cx.new(|cx| {
                let mut state = if range {
                    DatePickerState::range(window, cx)
                } else {
                    DatePickerState::new(window, cx)
                };
                state.set_date(date, window, cx);
                state
            });
            cx.subscribe(&state, |_, _, _: &DatePickerEvent, cx| cx.notify())
                .detach();
            state
        };
        let single = picker(false, Date::Single("2025-03-14".parse().ok()));
        let range = picker(
            true,
            Date::Range("2025-03-10".parse().ok(), "2025-03-21".parse().ok()),
        );
        let empty = picker(false, Date::Single(None));
        let disabled = picker(false, Date::Single("2025-03-03".parse().ok()));
        // A picker's calendar opens on today's month until it holds a date. Set a March 2025 date,
        // then clear it: clearing keeps the month, so the empty picker opens on March 2025 too.
        empty.update(cx, |state, cx| {
            state.set_date(Date::Single("2025-03-14".parse().ok()), window, cx);
            state.set_date(Date::Single(None), window, cx);
        });

        let timed = cx.new(|cx| {
            let mut state = DatePickerState::new(window, cx).time_precision(TimePrecision::Minute);
            state.set_date_time(
                DateTime::Single("2025-03-14T09:30:00".parse().ok()),
                window,
                cx,
            );
            state
        });
        cx.subscribe(&timed, |_, _, _: &DatePickerEvent, cx| cx.notify())
            .detach();

        Self {
            single,
            range,
            timed,
            empty,
            disabled,
        }
    }
}

/// One labelled row: the label, the picker, then the value it holds.
fn row(label: &'static str, picker: DatePicker, value: Option<SharedString>, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    h_flex()
        .gap_4()
        .child(
            div()
                .w_24()
                .flex_none()
                .text_sm()
                .text_color(muted)
                .child(label),
        )
        .child(div().w_64().flex_none().child(picker))
        .child(
            div()
                .text_sm()
                .text_color(muted)
                .child(value.unwrap_or_else(|| "No value".into())),
        )
}

impl Render for DatePickerStates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let day = |state: &Entity<DatePickerState>| state.read(cx).date().format("%Y-%m-%d");
        let (single, range, empty, disabled) = (
            day(&self.single),
            day(&self.range),
            day(&self.empty),
            day(&self.disabled),
        );
        let timed = self.timed.read(cx).date_time().format("%Y-%m-%d %H:%M");
        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row("Single", DatePicker::new(&self.single), single, cx))
                .child(row("Range", DatePicker::new(&self.range), range, cx))
                .child(row("With time", DatePicker::new(&self.timed), timed, cx))
                .child(row(
                    "Placeholder",
                    DatePicker::new(&self.empty)
                        .placeholder("Pick a date")
                        .cleanable(true),
                    empty,
                    cx,
                ))
                .child(row(
                    "Disabled",
                    DatePicker::new(&self.disabled).disabled(true),
                    disabled,
                    cx,
                )),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| DatePickerStates::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "date-picker-states",
        title: "Date picker",
        subject: Subject::Component("DatePicker"),
        size: (640, 280),
        source: include_str!("date_picker_states.rs"),
        build,
    }
}
