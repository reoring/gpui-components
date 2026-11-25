//! The Kit `Spinner` in its four sizes, in theme colours, with another loader icon, and inline
//! next to the work it stands for: Sync starts a spinner and Stop removes it. Spinners turn
//! continuously; under reduced motion they hold still.

use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::spinner::Spinner;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::prelude::FluentBuilder as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

struct SpinnerVariants {
    syncing: bool,
}

/// One labelled row: the label in a fixed column, the content after it.
fn row(label: &'static str, content: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .gap_4()
        .h_8()
        .child(
            div()
                .w_20()
                .flex_none()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .child(content)
}

impl Render for SpinnerVariants {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let colours = [
            theme.primary,
            theme.info,
            theme.success,
            theme.warning,
            theme.danger,
        ];
        let muted = theme.muted_foreground;
        let syncing = self.syncing;
        stage(cx).child(
            v_flex()
                .gap_3()
                .child(row(
                    "Sizes",
                    h_flex()
                        .gap_5()
                        .child(Spinner::new().xsmall())
                        .child(Spinner::new().small())
                        .child(Spinner::new())
                        .child(Spinner::new().large()),
                    cx,
                ))
                .child(row(
                    "Colours",
                    h_flex()
                        .gap_5()
                        .children(colours.map(|colour| Spinner::new().color(colour))),
                    cx,
                ))
                .child(row(
                    "Icon",
                    h_flex()
                        .gap_5()
                        .child(Spinner::new().icon(IconName::LoaderCircle))
                        .child(Spinner::new().icon(IconName::RefreshCw).color(muted)),
                    cx,
                ))
                .child(row(
                    "Inline",
                    h_flex()
                        .gap_3()
                        .child(
                            Button::new("sync")
                                .small()
                                .when(syncing, |button| button.outline().label("Stop"))
                                .when(!syncing, |button| button.primary().label("Sync"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.syncing = !this.syncing;
                                    cx.notify();
                                })),
                        )
                        .children(syncing.then(|| Spinner::new().small().color(muted)))
                        .child(div().text_sm().text_color(muted).child(if syncing {
                            "Syncing 12 files…"
                        } else {
                            "Up to date."
                        })),
                    cx,
                )),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| SpinnerVariants { syncing: true }).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "spinner-variants",
        title: "Spinner variants",
        subject: Subject::Component("Spinner"),
        size: (520, 212),
        source: include_str!("spinner_variants.rs"),
        build,
    }
}
