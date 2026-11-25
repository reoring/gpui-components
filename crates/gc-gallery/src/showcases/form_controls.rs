//! The Kit's boolean controls side by side: `Checkbox`, `Switch` and `Radio`, two live ones and
//! two disabled ones (on and off) per row, and a `RadioGroup` making one choice of three. Every
//! label names its control's state. The view holds the live values and each `on_click` writes
//! its value back, so a click (or Space on a focused control) flips the checkbox or switch; the
//! two live radios form one choice, so clicking the off one moves the selection to it.

use gc_showcase::gpui_kit::component::checkbox::Checkbox;
use gc_showcase::gpui_kit::component::radio::{Radio, RadioGroup};
use gc_showcase::gpui_kit::component::switch::Switch;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const PLANS: [&str; 3] = ["Free", "Pro", "Team"];

struct FormControls {
    checkboxes: [bool; 2],
    switches: [bool; 2],
    /// Which of the two live radios is on.
    radio: usize,
    plan: usize,
}

/// A live control's label: its state.
fn state_label(on: bool) -> &'static str {
    if on { "On" } else { "Off" }
}

/// The two disabled examples of a row, as (index, label, checked).
const DISABLED: [(usize, &str, bool); 2] = [(2, "Disabled on", true), (3, "Disabled off", false)];

/// One labelled row: the label in a fixed column, the content after it.
fn row(label: &'static str, content: impl IntoElement, cx: &App) -> Div {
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
        .child(content)
}

/// The four states of one control, in equal-width cells so the states line up across rows.
fn cells(controls: impl IntoIterator<Item = impl IntoElement>) -> Div {
    h_flex().gap_4().children(
        controls
            .into_iter()
            .map(|control| div().w_32().child(control)),
    )
}

impl Render for FormControls {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let checkboxes = (0..2)
            .map(|ix| {
                Checkbox::new(("checkbox", ix))
                    .label(state_label(self.checkboxes[ix]))
                    .checked(self.checkboxes[ix])
                    .on_click(cx.listener(move |this, on: &bool, _, cx| {
                        this.checkboxes[ix] = *on;
                        cx.notify();
                    }))
            })
            .chain(DISABLED.map(|(ix, label, checked)| {
                Checkbox::new(("checkbox", ix))
                    .label(label)
                    .checked(checked)
                    .disabled(true)
            }));
        let switches = (0..2)
            .map(|ix| {
                Switch::new(("switch", ix))
                    .label(state_label(self.switches[ix]))
                    .checked(self.switches[ix])
                    .on_click(cx.listener(move |this, on: &bool, _, cx| {
                        this.switches[ix] = *on;
                        cx.notify();
                    }))
            })
            .chain(DISABLED.map(|(ix, label, checked)| {
                Switch::new(("switch", ix))
                    .label(label)
                    .checked(checked)
                    .disabled(true)
            }));
        let radios = (0..2)
            .map(|ix| {
                Radio::new(("radio", ix))
                    .label(state_label(self.radio == ix))
                    .checked(self.radio == ix)
                    .on_click(cx.listener(move |this, _: &bool, _, cx| {
                        this.radio = ix;
                        cx.notify();
                    }))
            })
            .chain(DISABLED.map(|(ix, label, checked)| {
                Radio::new(("radio", ix))
                    .label(label)
                    .checked(checked)
                    .disabled(true)
            }));

        stage(cx).child(
            v_flex()
                .gap_5()
                .child(row("Checkbox", cells(checkboxes), cx))
                .child(row("Switch", cells(switches), cx))
                .child(row("Radio", cells(radios), cx))
                .child(row(
                    "Radio group",
                    RadioGroup::horizontal("plan")
                        .children(PLANS)
                        .selected_index(Some(self.plan))
                        .on_click(cx.listener(|this, ix: &usize, _, cx| {
                            this.plan = *ix;
                            cx.notify();
                        })),
                    cx,
                )),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| FormControls {
        checkboxes: [true, false],
        switches: [true, false],
        radio: 0,
        plan: 1,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "form-controls",
        title: "Form controls",
        subject: Subject::Component("Checkbox"),
        size: (720, 200),
        source: include_str!("form_controls.rs"),
        build,
    }
}
