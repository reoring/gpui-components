//! The smallest showcase: one label and one button that counts its clicks. It is the reference
//! for the showcase conventions and the first thing a host is tried against.

use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::label::Label;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _,
    Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

struct Smoke {
    clicks: usize,
}

impl Render for Smoke {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = match self.clicks {
            0 => "Not clicked yet".to_owned(),
            1 => "Clicked once".to_owned(),
            n => format!("Clicked {n} times"),
        };
        stage(cx).child(
            v_flex()
                .gap_3()
                .items_start()
                .child(Label::new("GPUI Kit renders off screen"))
                .child(
                    h_flex()
                        .gap_3()
                        .child(Button::new("primary").primary().label("Primary").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.clicks += 1;
                                cx.notify();
                            }),
                        ))
                        .child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(count),
                        ),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| Smoke { clicks: 0 }).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "smoke",
        title: "Smoke",
        subject: Subject::Component("Button"),
        size: (360, 160),
        source: include_str!("smoke.rs"),
        build,
    }
}
