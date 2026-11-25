//! The Kit `Separator`: horizontal and vertical, solid and dashed, with and without a label (the
//! Kit draws a label after the line, at its end). A vertical separator takes its parent's height,
//! so the toolbar row gives it one.

use gc_showcase::gpui_kit::component::separator::Separator;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

struct SeparatorVariants;

/// A muted caption over the example it names.
fn example(caption: &'static str, content: impl IntoElement, cx: &App) -> Div {
    v_flex()
        .gap_2()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(caption),
        )
        .child(content)
}

impl Render for SeparatorVariants {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(
            v_flex()
                .gap_5()
                .child(example("Horizontal", Separator::horizontal(), cx))
                .child(example(
                    "Horizontal, labelled",
                    Separator::horizontal().label("OR"),
                    cx,
                ))
                .child(example("Dashed", Separator::horizontal_dashed(), cx))
                .child(example(
                    "Dashed, labelled",
                    Separator::horizontal_dashed().label("Older messages"),
                    cx,
                ))
                .child(example(
                    "Vertical, solid and dashed",
                    h_flex()
                        .h_5()
                        .gap_3()
                        .text_sm()
                        .child("Edit")
                        .child(Separator::vertical())
                        .child("View")
                        .child(Separator::vertical())
                        .child("Help")
                        .child(Separator::vertical_dashed())
                        .child("Account"),
                    cx,
                )),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| SeparatorVariants).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "separator-variants",
        title: "Separator variants",
        subject: Subject::Component("Separator"),
        size: (420, 372),
        source: include_str!("separator_variants.rs"),
        build,
    }
}
