//! A Kit `TimeField`, the segmented time editor: hours and minutes, with seconds, on a 12-hour
//! clock, validated against office hours, and disabled. Each field owns a `TimeFieldState`;
//! click a segment and type digits or press Up / Down to edit it. The column on the right reads
//! the time back, and the validated row turns invalid outside 09:00–17:00.
//!
//! `NaiveTime` is chrono's type; parsing `HH:MM:SS` with `str::parse` builds one without naming
//! chrono, which the Kit does not re-export.

use gc_showcase::gpui_kit::component::time_field::{
    HourCycle, TimeField, TimeFieldEvent, TimeFieldState, TimePrecision,
};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, Entity, Hsla, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

/// Office hours as `HH:MM:SS`, which compares in time order as text.
const OPENS: &str = "09:00:00";
const CLOSES: &str = "17:00:00";

struct TimeFieldStates {
    minutes: Entity<TimeFieldState>,
    seconds: Entity<TimeFieldState>,
    twelve: Entity<TimeFieldState>,
    validated: Entity<TimeFieldState>,
    disabled: Entity<TimeFieldState>,
}

impl TimeFieldStates {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut field = |time: &str, precision: TimePrecision, hour_cycle: HourCycle| {
            let state = cx.new(|cx| {
                let mut state = TimeFieldState::new(window, cx)
                    .precision(precision)
                    .hour_cycle(hour_cycle);
                state.set_time(time.parse().unwrap_or_default(), window, cx);
                state
            });
            cx.subscribe(&state, |_, _, _: &TimeFieldEvent, cx| cx.notify())
                .detach();
            state
        };
        Self {
            minutes: field("09:30:00", TimePrecision::Minute, HourCycle::H23),
            seconds: field("14:05:30", TimePrecision::Second, HourCycle::H23),
            twelve: field("21:15:00", TimePrecision::Minute, HourCycle::H12),
            validated: field("18:30:00", TimePrecision::Minute, HourCycle::H23),
            disabled: field("12:00:00", TimePrecision::Minute, HourCycle::H23),
        }
    }
}

/// The time `state` holds, as `HH:MM:SS`.
fn time_of(state: &Entity<TimeFieldState>, cx: &App) -> String {
    state.read(cx).time().to_string()
}

/// One labelled row: the label, the field, then a note in `color`.
fn row(label: &'static str, field: TimeField, note: SharedString, color: Hsla, cx: &App) -> Div {
    h_flex()
        .gap_4()
        .child(
            div()
                .w_24()
                .flex_none()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .child(div().w_40().flex_none().child(field))
        .child(div().text_sm().text_color(color).child(note))
}

impl Render for TimeFieldStates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, danger) = (theme.muted_foreground, theme.danger);
        let value = |state: &Entity<TimeFieldState>| -> SharedString {
            format!("= {}", time_of(state, cx)).into()
        };

        let checked = time_of(&self.validated, cx);
        let open = (OPENS..=CLOSES).contains(&checked.as_str());
        let (note, note_color): (SharedString, _) = if open {
            ("Within office hours".into(), muted)
        } else {
            ("Outside 09:00–17:00".into(), danger)
        };

        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row(
                    "24-hour",
                    TimeField::new(&self.minutes),
                    value(&self.minutes),
                    muted,
                    cx,
                ))
                .child(row(
                    "Seconds",
                    TimeField::new(&self.seconds),
                    value(&self.seconds),
                    muted,
                    cx,
                ))
                .child(row(
                    "12-hour",
                    TimeField::new(&self.twelve),
                    value(&self.twelve),
                    muted,
                    cx,
                ))
                .child(row(
                    "Validated",
                    TimeField::new(&self.validated).invalid(!open),
                    note,
                    note_color,
                    cx,
                ))
                .child(row(
                    "Disabled",
                    TimeField::new(&self.disabled).disabled(true),
                    value(&self.disabled),
                    muted,
                    cx,
                )),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| TimeFieldStates::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "time-field-states",
        title: "Time field",
        subject: Subject::Component("TimeField"),
        size: (480, 280),
        source: include_str!("time_field_states.rs"),
        build,
    }
}
