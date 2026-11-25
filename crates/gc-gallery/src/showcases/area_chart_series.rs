//! The Kit's `AreaChart` with two series over a fixed week: each series a translucent fill under
//! a stroke in its theme chart colour, natural curves, the y axis and the hover tooltip with one
//! row per series. Each series is added with `y`, `stroke`, `fill` and `name`. The button group
//! turns series on and off (one always stays on); the showcase keeps which are shown.

use gc_showcase::gpui_kit::component::button::{Button, ButtonGroup};
use gc_showcase::gpui_kit::component::chart::AreaChart;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _,
    Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

/// `(day, desktop sessions, mobile sessions)`.
const WEEK: [(&str, f64, f64); 7] = [
    ("Mon", 120.0, 80.0),
    ("Tue", 160.0, 110.0),
    ("Wed", 140.0, 150.0),
    ("Thu", 210.0, 130.0),
    ("Fri", 180.0, 170.0),
    ("Sat", 90.0, 200.0),
    ("Sun", 70.0, 160.0),
];

const SERIES: [&str; 2] = ["Desktop", "Mobile"];

struct AreaChartSeries {
    shown: [bool; SERIES.len()],
}

impl Render for AreaChartSeries {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let colours = [theme.chart_1, theme.chart_2];

        let mut chart = AreaChart::new(WEEK)
            .x(|day| day.0)
            .y_axis(true)
            .y_tick_format(|tick| format!("{tick:.0}"));
        for (ix, name) in SERIES.iter().enumerate().filter(|(ix, _)| self.shown[*ix]) {
            chart = chart
                .y(move |day| if ix == 0 { day.1 } else { day.2 })
                .stroke(colours[ix])
                .fill(colours[ix].opacity(0.3))
                .natural()
                .name(*name);
        }

        let toggles = ButtonGroup::new("series")
            .multiple(true)
            .outline()
            .small()
            .children(
                SERIES
                    .iter()
                    .enumerate()
                    .map(|(ix, name)| Button::new(ix).label(*name).selected(self.shown[ix])),
            )
            .on_click(cx.listener(|this, selected: &Vec<usize>, _, cx| {
                if !selected.is_empty() {
                    this.shown = [0, 1].map(|ix| selected.contains(&ix));
                    cx.notify();
                }
            }));

        stage(cx).child(
            v_flex()
                .size_full()
                .gap_4()
                .child(
                    h_flex().gap_4().child(toggles).child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child("Sessions per day"),
                    ),
                )
                .child(div().flex_1().min_h_0().child(chart)),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| AreaChartSeries {
        shown: [true, true],
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "area-chart-series",
        title: "Area chart series",
        subject: Subject::Component("AreaChart"),
        size: (600, 360),
        source: include_str!("area_chart_series.rs"),
        build,
    }
}
