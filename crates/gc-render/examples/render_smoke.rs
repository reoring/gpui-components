//! Standalone verification vehicle: no dependency on a gallery or display server.

use std::process::ExitCode;

use gc_contract::ShowcaseKind;
use gc_showcase::{
    Showcase,
    gpui_kit::{self as kit, *},
    stage,
};
use kit::component::{
    Icon, IconName,
    button::{Button, ButtonVariants as _},
};

struct LabelButton;
impl Render for LabelButton {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx)
            .flex()
            .flex_col()
            .gap_4()
            .child(div().text_xl().child("Headless GPUI Kit"))
            .child(div().child("Real text, real components, no display."))
            .child(div().child(Button::new("continue").primary().label("Continue")))
    }
}

struct IconButton;
impl Render for IconButton {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx)
            .flex()
            .flex_col()
            .gap_4()
            .child(div().text_xl().child("Bundled Kit icons"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(Icon::new(IconName::Search))
                    .child("Search icon from the Kit asset source"),
            )
            .child(
                div().child(
                    Button::new("search")
                        .primary()
                        .icon(IconName::Search)
                        .label("Search"),
                ),
            )
    }
}

fn registry() -> Vec<Showcase> {
    vec![
        Showcase {
            id: "label-button",
            title: "Label and primary button",
            kind: ShowcaseKind::Component,
            component: Some("Button"),
            size: (420, 200),
            source: include_str!("render_smoke.rs"),
            build: |_, cx| cx.new(|_| LabelButton).into(),
        },
        Showcase {
            id: "kit-icon",
            title: "Bundled Kit icon",
            kind: ShowcaseKind::Component,
            component: Some("Icon"),
            size: (420, 200),
            source: include_str!("render_smoke.rs"),
            build: |_, cx| cx.new(|_| IconButton).into(),
        },
    ]
}

fn main() -> ExitCode {
    gc_render::main_with(registry)
}
