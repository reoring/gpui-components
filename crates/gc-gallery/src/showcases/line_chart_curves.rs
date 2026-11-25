//! The Kit's `LineChart`: twelve months of a fixed series with the y axis, a dashed reference
//! line at the average, a vertical grid line through each month and the hover crosshair and
//! tooltip, stroked in a theme chart colour. The segmented control picks the curve (natural,
//! linear or step) and the switch toggles a dot on each point; both live in the showcase.

use gc_showcase::gpui_kit::component::chart::LineChart;
use gc_showcase::gpui_kit::component::switch::Switch;
use gc_showcase::gpui_kit::component::tab::TabBar;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::prelude::FluentBuilder as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _,
    Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

/// `(month, temperature in °C)`.
const MONTHS: [(&str, f64); 12] = [
    ("Jan", 4.0),
    ("Feb", 5.5),
    ("Mar", 9.0),
    ("Apr", 13.0),
    ("May", 17.5),
    ("Jun", 21.0),
    ("Jul", 24.0),
    ("Aug", 23.5),
    ("Sep", 19.0),
    ("Oct", 14.0),
    ("Nov", 8.5),
    ("Dec", 5.0),
];

const CURVES: [&str; 3] = ["Natural", "Linear", "Step"];

struct LineChartCurves {
    curve: usize,
    dots: bool,
}

impl Render for LineChartCurves {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let average = MONTHS.iter().map(|month| month.1).sum::<f64>() / MONTHS.len() as f64;
        let chart = LineChart::new(MONTHS)
            .x(|month| month.0)
            .y(|month| month.1)
            .stroke(cx.theme().chart_1)
            .y_axis(true)
            .y_tick_format(|tick| format!("{tick:.0}°"))
            // Twelve points from edge to edge are eleven columns: a line through every month.
            .grid_columns(MONTHS.len() - 1)
            .reference_line(average)
            .name("Temperature")
            .map(|chart| match self.curve {
                0 => chart.natural(),
                1 => chart.linear(),
                _ => chart.step_after(),
            })
            .when(self.dots, |chart| chart.dot());

        stage(cx).child(
            v_flex()
                .size_full()
                .gap_4()
                .child(
                    h_flex()
                        .gap_6()
                        .child(
                            TabBar::new("curve")
                                .segmented()
                                .small()
                                .children(CURVES)
                                .selected_index(self.curve)
                                .on_click(cx.listener(|this, ix: &usize, _, cx| {
                                    this.curve = *ix;
                                    cx.notify();
                                })),
                        )
                        .child(
                            Switch::new("dots")
                                .label("Dots")
                                .checked(self.dots)
                                .on_click(cx.listener(|this, on: &bool, _, cx| {
                                    this.dots = *on;
                                    cx.notify();
                                })),
                        ),
                )
                .child(div().flex_1().min_h_0().child(chart)),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| LineChartCurves {
        curve: 0,
        dots: true,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "line-chart-curves",
        title: "Line chart curves",
        subject: Subject::Component("LineChart"),
        size: (640, 360),
        source: include_str!("line_chart_curves.rs"),
        build,
    }
}
