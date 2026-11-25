//! The Kit's `BarChart`: six months of fixed visits as bars with rounded tops, a value label on
//! each bar, the value axis with formatted ticks, dashed grid lines and the hover tooltip. Bars
//! take a theme chart colour. The segmented control switches the series; the chart draws its new
//! data in (`appear_key`), and hovering a bar shows its tooltip.

use gc_showcase::gpui_kit::component::chart::BarChart;
use gc_showcase::gpui_kit::component::tab::TabBar;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _,
    Window, div, px,
};
use gc_showcase::{Showcase, Subject, stage};

/// `(month, desktop visits, mobile visits)`.
const MONTHS: [(&str, f64, f64); 6] = [
    ("Jan", 186.0, 80.0),
    ("Feb", 305.0, 200.0),
    ("Mar", 237.0, 120.0),
    ("Apr", 73.0, 190.0),
    ("May", 209.0, 130.0),
    ("Jun", 214.0, 140.0),
];

const SERIES: [&str; 2] = ["Desktop", "Mobile"];

struct BarChartMonthly {
    series: usize,
}

impl Render for BarChartMonthly {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let series = self.series;
        let colour = [theme.chart_1, theme.chart_2][series];
        let value = move |month: &(&str, f64, f64)| if series == 0 { month.1 } else { month.2 };
        let total: f64 = MONTHS.iter().map(value).sum();

        let chart = BarChart::new(MONTHS)
            .band(|month| month.0)
            .value(value)
            .label(move |month| format!("{}", value(month)))
            .fill(move |_, _, _, _| colour)
            .corner_radii(px(4.))
            .value_axis(true)
            .value_tick_format(|tick| format!("{tick:.0}"))
            .name(SERIES[series])
            .appear_key(series);

        stage(cx).child(
            v_flex()
                .size_full()
                .gap_4()
                .child(
                    h_flex()
                        .justify_between()
                        .child(
                            TabBar::new("series")
                                .segmented()
                                .small()
                                .children(SERIES)
                                .selected_index(series)
                                .on_click(cx.listener(|this, ix: &usize, _, cx| {
                                    this.series = *ix;
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(format!("{} visits, January to June", total)),
                        ),
                )
                .child(div().flex_1().min_h_0().child(chart)),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| BarChartMonthly { series: 0 }).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "bar-chart-monthly",
        title: "Bar chart, monthly",
        subject: Subject::Component("BarChart"),
        size: (600, 360),
        source: include_str!("bar_chart_monthly.rs"),
        build,
    }
}
