//! A Kit `NumberInput`: a whole-number quantity clamped to 0–10, a decimal value stepping by
//! 0.5 with a unit suffix, an empty input with a placeholder, and a disabled one. Setting
//! `step`, `min` or `max` on the `InputState` lets the input step and clamp by itself; the
//! column on the right reads each value back, so the − and + buttons update it.

use gc_showcase::gpui_kit::component::input::{InputEvent, InputState, NumberInput};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

struct NumberInputStates {
    quantity: Entity<InputState>,
    delay: Entity<InputState>,
    empty: Entity<InputState>,
    disabled: Entity<InputState>,
}

impl NumberInputStates {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let quantity = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("3")
                .step(1.)
                .min(0.)
                .max(10.)
        });
        let delay = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("2.5")
                .step(0.5)
                .min(0.)
        });
        let empty = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Port")
                .step(1.)
                .min(1.)
                .max(65535.)
        });
        let disabled = cx.new(|cx| InputState::new(window, cx).default_value("8"));
        for state in [&quantity, &delay, &empty] {
            cx.subscribe(state, |_, _, event: &InputEvent, cx| {
                if let InputEvent::Change = event {
                    cx.notify();
                }
            })
            .detach();
        }
        Self {
            quantity,
            delay,
            empty,
            disabled,
        }
    }
}

/// One labelled row: the label, the input, then the value the input holds.
fn row(label: &'static str, input: NumberInput, state: &Entity<InputState>, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    let value = state.read(cx).value();
    let value: SharedString = if value.is_empty() {
        "No value".into()
    } else {
        format!("= {value}").into()
    };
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
        .child(div().w_48().flex_none().child(input.w_full()))
        .child(div().text_sm().text_color(muted).child(value))
}

impl Render for NumberInputStates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row(
                    "0 to 10",
                    NumberInput::new(&self.quantity).accessibility_label("Quantity"),
                    &self.quantity,
                    cx,
                ))
                .child(row(
                    "Step 0.5",
                    NumberInput::new(&self.delay)
                        .accessibility_label("Delay")
                        .suffix(div().text_sm().text_color(muted).child("s")),
                    &self.delay,
                    cx,
                ))
                .child(row(
                    "Placeholder",
                    NumberInput::new(&self.empty).accessibility_label("Port"),
                    &self.empty,
                    cx,
                ))
                .child(row(
                    "Disabled",
                    NumberInput::new(&self.disabled).disabled(true),
                    &self.disabled,
                    cx,
                )),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| NumberInputStates::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "number-input-states",
        title: "Number input",
        subject: Subject::Component("NumberInput"),
        size: (420, 232),
        source: include_str!("number_input_states.rs"),
        build,
    }
}
