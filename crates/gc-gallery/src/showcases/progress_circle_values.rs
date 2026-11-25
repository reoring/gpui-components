//! The Kit's `ProgressCircle`: one value that the − and + buttons change (the ring eases to it),
//! a large ring with its percentage inside (the circle takes children), the sizes, theme colours,
//! and the indeterminate loading state.

use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::progress::ProgressCircle;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div, px,
};
use gc_showcase::{Showcase, Subject, stage};

const STEP: f32 = 10.;

struct ProgressCircleValues {
    /// Percent, 0 to 100.
    value: f32,
}

impl ProgressCircleValues {
    fn step(&mut self, delta: f32, cx: &mut Context<Self>) {
        self.value = (self.value + delta).clamp(0., 100.);
        cx.notify();
    }
}

/// One labelled row: the label in a fixed column, the content after it.
fn row(label: &'static str, content: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .gap_4()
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

impl Render for ProgressCircleValues {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (success, warning, danger) = (theme.success, theme.warning, theme.danger);
        let value = self.value;
        stage(cx).child(
            v_flex()
                .gap_5()
                .child(row(
                    "Value",
                    h_flex()
                        .gap_4()
                        .child(
                            // `with_size` takes the ring's box; the ring is drawn at three
                            // quarters of it, so 80 px leaves room for "100%" inside.
                            ProgressCircle::new("value")
                                .value(value)
                                .with_size(px(80.))
                                .child(div().text_xs().child(format!("{value:.0}%"))),
                        )
                        .child(
                            Button::new("less")
                                .small()
                                .outline()
                                .icon(IconName::Minus)
                                .disabled(value <= 0.)
                                .on_click(cx.listener(|this, _, _, cx| this.step(-STEP, cx))),
                        )
                        .child(
                            Button::new("more")
                                .small()
                                .outline()
                                .icon(IconName::Plus)
                                .disabled(value >= 100.)
                                .on_click(cx.listener(|this, _, _, cx| this.step(STEP, cx))),
                        ),
                    cx,
                ))
                .child(row(
                    "Sizes",
                    h_flex()
                        .gap_4()
                        .child(ProgressCircle::new("xs").value(60.).xsmall())
                        .child(ProgressCircle::new("sm").value(60.).small())
                        .child(ProgressCircle::new("md").value(60.))
                        .child(ProgressCircle::new("lg").value(60.).large())
                        .child(ProgressCircle::new("px").value(60.).with_size(px(32.))),
                    cx,
                ))
                .child(row(
                    "Colours",
                    h_flex()
                        .gap_4()
                        .child(ProgressCircle::new("ok").value(100.).color(success).large())
                        .child(
                            ProgressCircle::new("warn")
                                .value(85.)
                                .color(warning)
                                .large(),
                        )
                        .child(ProgressCircle::new("full").value(97.).color(danger).large()),
                    cx,
                ))
                .child(row(
                    "Loading",
                    ProgressCircle::new("loading").loading(true).large(),
                    cx,
                )),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| ProgressCircleValues { value: 40. }).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "progress-circle-values",
        title: "Progress circle values",
        subject: Subject::Component("ProgressCircle"),
        size: (420, 240),
        source: include_str!("progress_circle_values.rs"),
        build,
    }
}
