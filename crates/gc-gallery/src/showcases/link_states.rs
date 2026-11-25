//! The Kit `Link`: one with an `href` that the system opens in a browser, one with a click
//! handler (it counts clicks here), and one inside a sentence. `Link::disabled` is not shown: in
//! Kit 0.8.0 it is stored but changes neither the look nor the click.

use gc_showcase::gpui_kit::component::link::Link;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

struct LinkStates {
    clicks: usize,
}

/// One labelled row: the caption in a fixed column, the content after it.
fn row(caption: &'static str, content: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .gap_4()
        .text_sm()
        .child(
            div()
                .w_20()
                .flex_none()
                .text_color(cx.theme().muted_foreground)
                .child(caption),
        )
        .child(content)
}

impl Render for LinkStates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(
            v_flex()
                .gap_3()
                .child(row(
                    "Href",
                    Link::new("docs")
                        .href("https://github.com/longbridge/gpui-component")
                        .child("GPUI Component on GitHub"),
                    cx,
                ))
                .child(row(
                    "Handler",
                    h_flex()
                        .gap_2()
                        .child(
                            Link::new("count")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.clicks += 1;
                                    cx.notify();
                                }))
                                .child("Count this click"),
                        )
                        .child(
                            div()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("{} clicks", self.clicks)),
                        ),
                    cx,
                ))
                .child(row(
                    "In text",
                    h_flex()
                        .child("Read the ")
                        .child(
                            Link::new("terms")
                                .href("https://www.apache.org/licenses/LICENSE-2.0")
                                .child("licence"),
                        )
                        .child(" before you ship."),
                    cx,
                )),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| LinkStates { clicks: 0 }).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "link-states",
        title: "Link states",
        subject: Subject::Component("Link"),
        size: (440, 150),
        source: include_str!("link_states.rs"),
        build,
    }
}
