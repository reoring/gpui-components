//! Kit `Popover`s. The first is controlled: its open state lives in the view (`open` plus
//! `on_open_change`), so it starts open with an arrow, and its Done button, a click outside or
//! Escape closes it. The second opens on a right click, the third is anchored to its trigger's
//! right edge; both keep their own state.

use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::popover::Popover;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    Anchor, AnyView, App, AppContext as _, Context, FontWeight, IntoElement, MouseButton,
    ParentElement as _, Render, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

struct PopoverOpen {
    share_open: bool,
}

impl Render for PopoverOpen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        stage(cx).child(
            v_flex()
                .gap_3()
                .child(div().text_sm().text_color(muted).child(if self.share_open {
                    "Controlled popover: open"
                } else {
                    "Controlled popover: closed. Click Share to open it."
                }))
                .child(
                    h_flex()
                        .gap_3()
                        .child(
                            Popover::new("share")
                                .open(self.share_open)
                                .on_open_change(cx.listener(|this, open: &bool, _, cx| {
                                    this.share_open = *open;
                                    cx.notify();
                                }))
                                .arrow(true)
                                .trigger(Button::new("share-trigger").primary().label("Share"))
                                .content(move |_, _, cx| {
                                    v_flex()
                                        .w_64()
                                        .gap_2()
                                        .child(
                                            div()
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .child("Share “Roadmap”"),
                                        )
                                        .child(
                                            div()
                                                .text_sm()
                                                .text_color(cx.theme().muted_foreground)
                                                .child("Anyone with the link can view it."),
                                        )
                                        .child(
                                            h_flex().justify_end().child(
                                                Button::new("done")
                                                    .small()
                                                    .primary()
                                                    .label("Done")
                                                    .on_click(cx.listener(
                                                        |state, _, window, cx| {
                                                            state.dismiss(window, cx)
                                                        },
                                                    )),
                                            ),
                                        )
                                }),
                        )
                        .child(
                            Popover::new("right-click")
                                .mouse_button(MouseButton::Right)
                                .trigger(
                                    Button::new("right-trigger")
                                        .outline()
                                        .label("Right-click me"),
                                )
                                .child(div().text_sm().child("Opened with the right button.")),
                        )
                        .child(
                            Popover::new("top-right")
                                .anchor(Anchor::TopRight)
                                .trigger(
                                    Button::new("anchored-trigger")
                                        .outline()
                                        .label("Anchored right"),
                                )
                                .child(
                                    div()
                                        .text_sm()
                                        .child("Aligned to the trigger's right edge."),
                                ),
                        ),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| PopoverOpen { share_open: true }).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "popover-open",
        title: "Popover, open",
        subject: Subject::Component("Popover"),
        size: (560, 260),
        source: include_str!("popover_open.rs"),
        build,
    }
}
