//! The Kit's `Breadcrumb`: a path of `BreadcrumbItem`s split by chevrons, the last one the current
//! place. The live trail keeps its depth in the showcase: click an earlier crumb to go up to it,
//! and the folder buttons below go back down. The second trail shows a disabled crumb and a short
//! path.

use gc_showcase::gpui_kit::component::breadcrumb::{Breadcrumb, BreadcrumbItem};
use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

/// The full path; the trail shows its first `depth` folders.
const PATH: [&str; 5] = [
    "Home",
    "Projects",
    "gpui-components",
    "crates",
    "gc-gallery",
];

struct BreadcrumbPath {
    depth: usize,
}

/// One labelled row: the label in a fixed column, the content after it.
fn row(label: &'static str, content: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .gap_4()
        .child(
            div()
                .w_24()
                .flex_none()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .child(content)
}

impl Render for BreadcrumbPath {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let trail = Breadcrumb::new().children(PATH[..self.depth].iter().enumerate().map(
            |(ix, folder)| {
                BreadcrumbItem::new(*folder).on_click(cx.listener(move |this, _, _, cx| {
                    this.depth = ix + 1;
                    cx.notify();
                }))
            },
        ));

        let deeper = h_flex()
            .gap_2()
            .children(PATH.iter().enumerate().skip(1).map(|(ix, folder)| {
                Button::new(("open", ix))
                    .small()
                    .outline()
                    .label(*folder)
                    .selected(ix + 1 == self.depth)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.depth = ix + 1;
                        cx.notify();
                    }))
            }));

        stage(cx).child(
            v_flex()
                .gap_5()
                .child(row("Live", div().id("live").child(trail), cx))
                .child(row("Open", deeper, cx))
                .child(row(
                    "Disabled",
                    div().id("disabled").child(
                        Breadcrumb::new()
                            .child("Workspace")
                            .child(BreadcrumbItem::new("Archive").disabled(true))
                            .child("2025"),
                    ),
                    cx,
                ))
                .child(row(
                    "Short",
                    div()
                        .id("short")
                        .child(Breadcrumb::new().child("Settings").child("Account")),
                    cx,
                )),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| BreadcrumbPath { depth: PATH.len() }).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "breadcrumb-path",
        title: "Breadcrumb path",
        subject: Subject::Component("Breadcrumb"),
        size: (640, 200),
        source: include_str!("breadcrumb_path.rs"),
        build,
    }
}
