//! The Kit's linear `Progress` bar: one value that the − and + buttons change (the bar eases to
//! it), then the four sizes, theme colours, and the indeterminate loading state.

use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::progress::Progress;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const STEP: f32 = 10.;

struct ProgressValues {
    /// Percent, 0 to 100.
    value: f32,
}

impl ProgressValues {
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

/// A bar in a fixed-width cell, so bars of different rows line up.
fn bar(progress: Progress) -> Div {
    div().w_24().child(progress)
}

impl Render for ProgressValues {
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
                        .child(div().w_64().child(Progress::new("value").value(value)))
                        .child(div().w_10().text_sm().child(format!("{value:.0}%")))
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
                        .child(bar(Progress::new("xs").value(60.).xsmall()))
                        .child(bar(Progress::new("sm").value(60.).small()))
                        .child(bar(Progress::new("md").value(60.)))
                        .child(bar(Progress::new("lg").value(60.).large())),
                    cx,
                ))
                .child(row(
                    "Colours",
                    h_flex()
                        .gap_4()
                        .child(bar(Progress::new("ok").value(100.).color(success)))
                        .child(bar(Progress::new("warn").value(85.).color(warning)))
                        .child(bar(Progress::new("full").value(97.).color(danger))),
                    cx,
                ))
                .child(row(
                    "Loading",
                    div().w_64().child(Progress::new("loading").loading(true)),
                    cx,
                )),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| ProgressValues { value: 40. }).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "progress-values",
        title: "Progress bar values",
        subject: Subject::Component("Progress"),
        size: (600, 196),
        source: include_str!("progress_values.rs"),
        build,
    }
}
