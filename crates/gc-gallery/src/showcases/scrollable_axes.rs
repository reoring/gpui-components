//! The Kit's `Scrollable`, made from any `div` with `overflow_y_scrollbar`, `overflow_x_scrollbar`
//! or `overflow_scrollbar`: the element itself becomes the scroll area and gets the Kit's
//! scrollbars on top. Vertical, horizontal and both axes, each with more content than fits. Scroll
//! with the wheel or trackpad, or drag a scrollbar: by default the theme shows scrollbars while
//! scrolling, so the first frame shows none.

use gc_showcase::gpui_kit::component::scroll::ScrollableElement as _;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

struct ScrollableAxes;

/// A titled, bordered frame of fixed height around one scroll area.
fn frame(title: &'static str, area: impl IntoElement, cx: &App) -> Div {
    let theme = cx.theme();
    v_flex()
        .flex_1()
        .min_w_0()
        .gap_2()
        .child(
            div()
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(title),
        )
        .child(
            div()
                .h_56()
                .rounded(theme.radius)
                .border_1()
                .border_color(theme.border)
                .overflow_hidden()
                .child(area),
        )
}

impl Render for ScrollableAxes {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();

        let vertical = v_flex()
            .id("vertical")
            .size_full()
            .p_3()
            .gap_2()
            .children((1..=30).map(|n| div().text_sm().child(format!("Line {n}"))))
            .overflow_y_scrollbar();

        let horizontal = h_flex()
            .id("horizontal")
            .size_full()
            .p_3()
            .gap_2()
            .items_start()
            .children((1..=16).map(|n| {
                div()
                    .flex_none()
                    .w_24()
                    .h_20()
                    .rounded(theme.radius)
                    .bg(theme.secondary)
                    .p_2()
                    .text_sm()
                    .child(format!("Card {n}"))
            }))
            .overflow_x_scrollbar();

        let both = v_flex()
            .id("both")
            .size_full()
            .p_3()
            .gap_1()
            .children((0..20).map(|row| {
                h_flex().gap_1().children((0..12).map(move |col| {
                    div()
                        .flex_none()
                        .w_16()
                        .py_1()
                        .text_xs()
                        .text_center()
                        .bg(theme.muted)
                        .child(format!("{}{}", char::from(b'A' + col as u8), row + 1))
                }))
            }))
            .overflow_scrollbar();

        stage(cx).child(
            h_flex()
                .gap_4()
                .items_start()
                .child(frame("Vertical", vertical, cx))
                .child(frame("Horizontal", horizontal, cx))
                .child(frame("Both axes", both, cx)),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| ScrollableAxes).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "scrollable-axes",
        title: "Scrollable axes",
        subject: Subject::Component("Scrollable"),
        size: (720, 310),
        source: include_str!("scrollable_axes.rs"),
        build,
    }
}
