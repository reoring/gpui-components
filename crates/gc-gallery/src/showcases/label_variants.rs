//! The Kit `Label`: plain, with muted secondary text, with matched text highlighted (anywhere or
//! as a prefix), and masked like a password; the eye button masks and unmasks it.

use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::label::{HighlightsMatch, Label};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

struct LabelVariants {
    masked: bool,
}

/// One labelled row: the caption in a fixed column, the content after it.
fn row(caption: &'static str, content: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .gap_4()
        .h_7()
        .child(
            div()
                .w_24()
                .flex_none()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(caption),
        )
        .child(content)
}

impl Render for LabelVariants {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let masked = self.masked;
        stage(cx).child(
            v_flex()
                .gap_2()
                .child(row("Plain", Label::new("Display name"), cx))
                .child(row(
                    "Secondary",
                    Label::new("Display name").secondary("(optional)"),
                    cx,
                ))
                .child(row(
                    "Highlight",
                    Label::new("Open recent project").highlights("rec"),
                    cx,
                ))
                .child(row(
                    "Prefix",
                    Label::new("project-settings.json")
                        .highlights(HighlightsMatch::Prefix("proj".into())),
                    cx,
                ))
                .child(row(
                    "Masked",
                    h_flex()
                        .gap_2()
                        // A fixed width holds the eye button in place whichever form shows.
                        .child(
                            div()
                                .w_48()
                                .child(Label::new("hunter2-correct-horse").masked(masked)),
                        )
                        .child(
                            Button::new("reveal")
                                .ghost()
                                .xsmall()
                                .icon(if masked {
                                    IconName::Eye
                                } else {
                                    IconName::EyeOff
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.masked = !this.masked;
                                    cx.notify();
                                })),
                        ),
                    cx,
                )),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| LabelVariants { masked: true }).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "label-variants",
        title: "Label variants",
        subject: Subject::Component("Label"),
        size: (420, 220),
        source: include_str!("label_variants.rs"),
        build,
    }
}
