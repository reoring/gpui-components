//! A Kit `Switch` in each of its states: labelled switches that toggle, the four sizes, a
//! switch drawn in the theme's success colour, and disabled switches on and off. Every enabled
//! switch reads its value from the view and writes it back in `on_click`, so clicking one
//! (or pressing Space on it) flips it.

use gc_showcase::gpui_kit::component::switch::Switch;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, Size, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const SETTINGS: [&str; 3] = ["Wi-Fi", "Bluetooth", "Airplane mode"];
const SIZES: [(Size, &str); 4] = [
    (Size::XSmall, "xsmall"),
    (Size::Small, "small"),
    (Size::Medium, "medium"),
    (Size::Large, "large"),
];

struct SwitchStates {
    settings: [bool; 3],
    sized: bool,
    synced: bool,
}

/// One labelled row: the label in a fixed column, the switches after it.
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

impl Render for SwitchStates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = SETTINGS.iter().enumerate().map(|(ix, &label)| {
            Switch::new(("setting", ix))
                .label(label)
                .checked(self.settings[ix])
                .on_click(cx.listener(move |this, on: &bool, _, cx| {
                    this.settings[ix] = *on;
                    cx.notify();
                }))
        });
        let sizes = SIZES.iter().map(|&(size, label)| {
            Switch::new(label)
                .with_size(size)
                .label(label)
                .checked(self.sized)
                .on_click(cx.listener(|this, on: &bool, _, cx| {
                    this.sized = *on;
                    cx.notify();
                }))
        });

        stage(cx).child(
            v_flex()
                .gap_5()
                .child(row("Toggle", h_flex().gap_6().children(settings), cx))
                .child(row("Sizes", h_flex().gap_6().children(sizes), cx))
                .child(row(
                    "Colour",
                    Switch::new("synced")
                        .label("Synced")
                        .color(cx.theme().success)
                        .checked(self.synced)
                        .on_click(cx.listener(|this, on: &bool, _, cx| {
                            this.synced = *on;
                            cx.notify();
                        })),
                    cx,
                ))
                .child(row(
                    "Disabled",
                    h_flex()
                        .gap_6()
                        .child(
                            Switch::new("disabled-on")
                                .label("On")
                                .checked(true)
                                .disabled(true),
                        )
                        .child(Switch::new("disabled-off").label("Off").disabled(true)),
                    cx,
                )),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| SwitchStates {
        settings: [true, false, false],
        sized: true,
        synced: true,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "switch-states",
        title: "Switch",
        subject: Subject::Component("Switch"),
        size: (600, 216),
        source: include_str!("switch_states.rs"),
        build,
    }
}
