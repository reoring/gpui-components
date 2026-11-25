//! The plot `Tooltip` (`component::plot::tooltip`), the overlay the Kit's charts draw over a
//! hovered datum, here on a small hand-laid column plot as a custom plot would use it: a band
//! crosshair on the column, a haloed dot on its top, and a box with a title, a swatched series
//! row and a plain row whose value is coloured by its sign. April starts hovered; resting the
//! pointer on (or clicking) another column moves the overlay there, and it stays on the last
//! column hovered.

use gc_showcase::gpui_kit::component::plot::tooltip::{CrossLine, Dot, Tooltip};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div, point,
    px, size,
};
use gc_showcase::{Showcase, Subject, stage};

const PLOT_W: f32 = 480.;
const PLOT_H: f32 = 180.;
const BAR_W: f32 = 28.;
/// Room above the tallest column.
const HEADROOM: f32 = 24.;

/// (month, visits in thousands).
const DATA: [(&str, f32); 6] = [
    ("Jan", 42.),
    ("Feb", 51.),
    ("Mar", 47.),
    ("Apr", 63.),
    ("May", 58.),
    ("Jun", 71.),
];

/// The x of a column's centre and the y of its top, in plot coordinates.
fn column_top(ix: usize) -> (f32, f32) {
    let max = DATA.iter().map(|(_, v)| *v).fold(0., f32::max);
    let slot = PLOT_W / DATA.len() as f32;
    let height = DATA[ix].1 / max * (PLOT_H - HEADROOM);
    (slot * (ix as f32 + 0.5), PLOT_H - height)
}

/// The change from the previous month, in percent.
fn change(ix: usize) -> Option<f32> {
    let previous = DATA.get(ix.checked_sub(1)?)?.1;
    Some((DATA[ix].1 - previous) / previous * 100.)
}

struct PlotTooltip {
    hovered: usize,
}

impl Render for PlotTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (series, success, danger) = (theme.chart_1, theme.success, theme.danger);
        let columns = (0..DATA.len()).map(|ix| {
            let (x, top) = column_top(ix);
            div()
                .id(("column", ix))
                .absolute()
                .left(px(x - BAR_W / 2.))
                .top(px(top))
                .w(px(BAR_W))
                .h(px(PLOT_H - top))
                .rounded_t(theme.radius)
                .bg(series)
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    if *hovered {
                        this.hovered = ix;
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.hovered = ix;
                    cx.notify();
                }))
        });
        let ix = self.hovered;
        let (x, top) = column_top(ix);
        let datum = point(px(x), px(top));
        let tooltip = Tooltip::new(datum, size(px(PLOT_W), px(PLOT_H)))
            .gap(px(8.))
            .cross_line(CrossLine::new(datum).span(0., PLOT_H).band(px(BAR_W + 12.)))
            .dots([Dot::new(datum)
                .size(px(8.))
                .halo(px(18.))
                .fill(series)
                .stroke(theme.background)])
            .title(format!("{} 2026", DATA[ix].0))
            .row(series, "Visits", format!("{:.0}k", DATA[ix].1));
        let tooltip = match change(ix) {
            Some(change) => tooltip
                .plain_row("Change", format!("{change:+.0}%"))
                .value_color(if change < 0. { danger } else { success }),
            None => tooltip.plain_row("Change", "first month"),
        };
        stage(cx).child(
            v_flex()
                .gap_2()
                .child(
                    div()
                        .relative()
                        .w(px(PLOT_W))
                        .h(px(PLOT_H))
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .children(columns)
                        .child(tooltip),
                )
                .child(
                    h_flex()
                        .w(px(PLOT_W))
                        .children(DATA.iter().map(|(month, _)| {
                            div()
                                .flex_1()
                                .text_center()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(*month)
                        })),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| PlotTooltip { hovered: 3 }).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "plot-tooltip-datum",
        title: "Plot tooltip on a hovered datum",
        subject: Subject::Component("tooltip::Tooltip"),
        size: (528, 256),
        source: include_str!("plot_tooltip_datum.rs"),
        build,
    }
}
