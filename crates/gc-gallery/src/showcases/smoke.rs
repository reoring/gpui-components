//! The smallest showcase: one label and one button. It is the reference for the showcase
//! conventions and the first thing a host is tried against.

use gc_contract::ShowcaseKind;
use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::label::Label;
use gc_showcase::gpui_kit::component::v_flex;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _,
    Window,
};
use gc_showcase::{Showcase, stage};

struct Smoke;

impl Render for Smoke {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(
            v_flex()
                .gap_3()
                .items_start()
                .child(Label::new("GPUI Kit renders off screen"))
                .child(Button::new("primary").primary().label("Primary")),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| Smoke).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "smoke",
        title: "Smoke",
        kind: ShowcaseKind::Component,
        component: Some("Button"),
        size: (360, 160),
        source: include_str!("smoke.rs"),
        build,
    }
}
