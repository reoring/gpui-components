//! A single-line Kit `Input` in its common states: empty with a placeholder, filled (with the
//! clear button), disabled, and with a prefix icon or a suffix unit. Each input owns an
//! `InputState` entity, created once in the view's constructor and kept across renders.

use gc_contract::ShowcaseKind;
use gc_showcase::gpui_kit::component::input::{Input, InputState};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Icon, IconName, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, stage};

struct InputBasic {
    empty: Entity<InputState>,
    filled: Entity<InputState>,
    disabled: Entity<InputState>,
    search: Entity<InputState>,
    width: Entity<InputState>,
}

impl InputBasic {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut input = |placeholder: &'static str, value: &'static str| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(placeholder)
                    .default_value(value)
            })
        };
        Self {
            empty: input("Your name", ""),
            filled: input("Your name", "Ada Lovelace"),
            disabled: input("Workspace id", "ws-2f91c"),
            search: input("Search components", ""),
            width: input("Width", "960"),
        }
    }
}

/// One labelled row: the label in a fixed column, the input after it.
fn row(label: &'static str, input: Input, cx: &App) -> Div {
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
        .child(input.w_72())
}

impl Render for InputBasic {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row("Placeholder", Input::new(&self.empty), cx))
                .child(row("Filled", Input::new(&self.filled).cleanable(true), cx))
                .child(row(
                    "Disabled",
                    Input::new(&self.disabled).disabled(true),
                    cx,
                ))
                .child(row(
                    "Prefix",
                    Input::new(&self.search).prefix(Icon::new(IconName::Search).text_color(muted)),
                    cx,
                ))
                .child(row(
                    "Suffix",
                    Input::new(&self.width).suffix(div().text_sm().text_color(muted).child("px")),
                    cx,
                )),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| InputBasic::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "input-basic",
        title: "Input",
        kind: ShowcaseKind::Component,
        component: Some("Input"),
        size: (448, 272),
        source: include_str!("input_basic.rs"),
        build,
    }
}
