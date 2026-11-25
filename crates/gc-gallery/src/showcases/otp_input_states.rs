//! A Kit `OtpInput` for one-time codes: an empty six-digit code in two groups, a partly typed
//! code, a masked four-digit PIN in one group, and a disabled code. Each input owns an
//! `OtpState` of a fixed length; the column on the right reports how far each code is filled,
//! so typing digits (or Backspace) updates it.

use gc_showcase::gpui_kit::component::input::{OtpEvent, OtpInput, OtpState};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

struct OtpInputStates {
    empty: Entity<OtpState>,
    partial: Entity<OtpState>,
    pin: Entity<OtpState>,
    disabled: Entity<OtpState>,
}

impl OtpInputStates {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut code = |length: usize, value: &'static str, masked: bool| {
            let state = cx.new(|cx| {
                OtpState::new(length, window, cx)
                    .default_value(value)
                    .masked(masked)
            });
            cx.subscribe(&state, |_, _, event: &OtpEvent, cx| {
                if matches!(event, OtpEvent::Change | OtpEvent::Complete) {
                    cx.notify();
                }
            })
            .detach();
            state
        };
        Self {
            empty: code(6, "", false),
            partial: code(6, "4829", false),
            pin: code(4, "2580", true),
            disabled: code(6, "193746", false),
        }
    }
}

/// "Complete" for a full code, otherwise how many digits are in.
fn progress(state: &Entity<OtpState>, cx: &App) -> SharedString {
    let state = state.read(cx);
    let typed = state.value().chars().count();
    if typed == state.len() {
        "Complete".into()
    } else {
        format!("{typed} of {}", state.len()).into()
    }
}

/// One labelled row: the label, the code, then how far it is filled.
fn row(label: &'static str, input: OtpInput, state: &Entity<OtpState>, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    h_flex()
        .gap_4()
        .child(
            div()
                .w_20()
                .flex_none()
                .text_sm()
                .text_color(muted)
                .child(label),
        )
        .child(h_flex().w_64().flex_none().child(input))
        .child(div().text_sm().text_color(muted).child(progress(state, cx)))
}

impl Render for OtpInputStates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row("Empty", OtpInput::new(&self.empty), &self.empty, cx))
                .child(row(
                    "Partial",
                    OtpInput::new(&self.partial),
                    &self.partial,
                    cx,
                ))
                .child(row(
                    "Masked",
                    OtpInput::new(&self.pin).groups(1),
                    &self.pin,
                    cx,
                ))
                .child(row(
                    "Disabled",
                    OtpInput::new(&self.disabled).disabled(true),
                    &self.disabled,
                    cx,
                )),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| OtpInputStates::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "otp-input-states",
        title: "OTP input",
        subject: Subject::Component("OtpInput"),
        size: (520, 248),
        source: include_str!("otp_input_states.rs"),
        build,
    }
}
