//! A Kit `Slider` with its value beside it: a single value, a range with two thumbs, a value
//! stepping by tens, a disabled slider, and three vertical sliders as an equalizer. Each slider
//! owns a `SliderState` (min, max, step, value); the labels are read from those states, so
//! dragging a thumb or clicking the track updates them.

use gc_showcase::gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const BANDS: [&str; 3] = ["Bass", "Mid", "Treble"];

struct SliderValues {
    volume: Entity<SliderState>,
    price: Entity<SliderState>,
    opacity: Entity<SliderState>,
    disabled: Entity<SliderState>,
    bands: [Entity<SliderState>; 3],
}

impl SliderValues {
    fn new(cx: &mut Context<Self>) -> Self {
        let mut slider = |state: SliderState| {
            let state = cx.new(|_| state);
            cx.subscribe(&state, |_, _, _: &SliderEvent, cx| cx.notify())
                .detach();
            state
        };
        Self {
            volume: slider(SliderState::new().default_value(40.)),
            price: slider(
                SliderState::new()
                    .max(200.)
                    .step(5.)
                    .default_value((40., 120.)),
            ),
            opacity: slider(SliderState::new().step(10.).default_value(70.)),
            disabled: slider(SliderState::new().default_value(30.)),
            bands: [
                slider(SliderState::new().min(-12.).max(12.).default_value(4.)),
                slider(SliderState::new().min(-12.).max(12.).default_value(-2.)),
                slider(SliderState::new().min(-12.).max(12.).default_value(6.)),
            ],
        }
    }
}

/// One labelled row: the label, the slider, then its value.
fn row(label: &'static str, slider: Slider, value: SharedString, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    h_flex()
        .gap_4()
        .child(
            div()
                .w_20()
                .flex_none()
                .text_sm()
                .text_color(muted)
                .child(label),
        )
        .child(div().w_64().flex_none().child(slider.w_full()))
        .child(div().text_sm().child(value))
}

impl Render for SliderValues {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let volume = self.volume.read(cx).value().end();
        let price = self.price.read(cx).value();
        let opacity = self.opacity.read(cx).value().end();
        let disabled = self.disabled.read(cx).value().end();

        // Each band has a fixed width, so a wider reading ("+11 dB") never moves the sliders
        // sideways under a dragging pointer.
        let bands = BANDS.iter().zip(&self.bands).map(|(&name, state)| {
            let gain = state.read(cx).value().end();
            v_flex()
                .w_16()
                .flex_none()
                .items_center()
                .gap_2()
                .child(div().text_sm().child(format!("{gain:+.0} dB")))
                .child(
                    Slider::new(state)
                        .vertical()
                        .accessibility_label(name)
                        // The Kit's slider grows from a zero basis (`flex_1`); in a column of
                        // content height that leaves a vertical slider no height at all.
                        .flex_none()
                        .h_24(),
                )
                .child(div().text_xs().text_color(muted).child(name))
        });

        stage(cx).child(
            v_flex()
                .gap_5()
                .child(row(
                    "Volume",
                    Slider::new(&self.volume).accessibility_label("Volume"),
                    format!("{volume:.0}").into(),
                    cx,
                ))
                .child(row(
                    "Range",
                    Slider::new(&self.price).accessibility_label("Price"),
                    format!("${:.0} – ${:.0}", price.start(), price.end()).into(),
                    cx,
                ))
                .child(row(
                    "Step 10",
                    Slider::new(&self.opacity).accessibility_label("Opacity"),
                    format!("{opacity:.0}%").into(),
                    cx,
                ))
                .child(row(
                    "Disabled",
                    Slider::new(&self.disabled).disabled(true),
                    format!("{disabled:.0}").into(),
                    cx,
                ))
                .child(
                    h_flex()
                        .items_start()
                        .gap_4()
                        .child(
                            div()
                                .w_20()
                                .flex_none()
                                .text_sm()
                                .text_color(muted)
                                .child("Vertical"),
                        )
                        .child(h_flex().gap_2().children(bands)),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(SliderValues::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "slider-values",
        title: "Slider",
        subject: Subject::Component("Slider"),
        size: (504, 384),
        source: include_str!("slider_values.rs"),
        build,
    }
}
