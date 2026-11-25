//! The Kit's `PieChart`: a fixed browser share as slices in the theme's five chart colours, a
//! label beside each slice, a small pad angle and the hover tooltip, which names the slice and
//! its share. The segmented control switches between a pie and a donut (`inner_radius`); click a
//! legend row to leave that slice out or bring it back (one always stays).

use gc_showcase::gpui_kit::component::chart::PieChart;
use gc_showcase::gpui_kit::component::tab::TabBar;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

/// `(browser, share in percent)`.
const SHARE: [(&str, f32); 5] = [
    ("Chrome", 62.0),
    ("Safari", 19.0),
    ("Edge", 6.0),
    ("Firefox", 5.0),
    ("Other", 8.0),
];

struct PieChartShare {
    donut: bool,
    shown: [bool; SHARE.len()],
}

impl Render for PieChartShare {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let colours: [Hsla; 5] = [
            theme.chart_1,
            theme.chart_2,
            theme.chart_3,
            theme.chart_4,
            theme.chart_5,
        ];
        let slices: Vec<(usize, &str, f32)> = SHARE
            .iter()
            .enumerate()
            .filter(|(ix, _)| self.shown[*ix])
            .map(|(ix, &(name, share))| (ix, name, share))
            .collect();

        let chart = PieChart::new(slices)
            .value(|slice| slice.2)
            .color(move |slice| colours[slice.0])
            .label(|slice| slice.1.into())
            .outer_radius(100.)
            .inner_radius(if self.donut { 60. } else { 0. })
            .pad_angle(0.02)
            .name("Share")
            // The row names the hovered browser and its share as the legend writes it; the
            // default would read "Share 6 (6.0%)", naming the series instead of the slice.
            .tooltip_name(|slice| slice.1.into())
            .tooltip_value(|_, share, _| format!("{share:.0}%").into());

        let legend =
            v_flex()
                .gap_1()
                .children(SHARE.iter().enumerate().map(|(ix, &(name, share))| {
                    let shown = self.shown[ix];
                    h_flex()
                        .id(("legend", ix))
                        .gap_2()
                        .px_2()
                        .py_1()
                        .rounded(theme.radius)
                        .cursor_pointer()
                        .hover(|row| row.bg(theme.secondary_hover))
                        .text_sm()
                        .text_color(if shown {
                            theme.foreground
                        } else {
                            theme.muted_foreground
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let mut shown = this.shown;
                            shown[ix] = !shown[ix];
                            if shown.contains(&true) {
                                this.shown = shown;
                                cx.notify();
                            }
                        }))
                        .child(div().size_3().rounded_full().bg(if shown {
                            colours[ix]
                        } else {
                            theme.muted
                        }))
                        .child(div().w_16().child(name))
                        .child(format!("{share:.0}%"))
                }));

        stage(cx).child(
            v_flex()
                .size_full()
                .gap_4()
                .child(
                    h_flex().child(
                        TabBar::new("shape")
                            .segmented()
                            .small()
                            .children(["Pie", "Donut"])
                            .selected_index(usize::from(self.donut))
                            .on_click(cx.listener(|this, ix: &usize, _, cx| {
                                this.donut = *ix == 1;
                                cx.notify();
                            })),
                    ),
                )
                .child(
                    h_flex()
                        .flex_1()
                        .min_h_0()
                        .gap_4()
                        .child(div().flex_1().h_full().child(chart))
                        .child(legend),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| PieChartShare {
        donut: true,
        shown: [true; SHARE.len()],
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "pie-chart-share",
        title: "Pie chart share",
        subject: Subject::Component("PieChart"),
        size: (600, 360),
        source: include_str!("pie_chart_share.rs"),
        build,
    }
}
