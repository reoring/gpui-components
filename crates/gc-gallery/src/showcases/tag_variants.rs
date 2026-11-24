//! The Kit's `Tag`, a small status label: the semantic variants filled and outlined, the two
//! supported sizes, and pill corners. Every variant takes its colours from the theme's tokens.

use gc_contract::ShowcaseKind;
use gc_showcase::gpui_kit::component::tag::Tag;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, stage};

struct TagVariants;

/// The semantic variants, in the order every row shows them.
fn variants() -> [(Tag, &'static str); 6] {
    [
        (Tag::primary(), "Primary"),
        (Tag::secondary(), "Secondary"),
        (Tag::danger(), "Danger"),
        (Tag::success(), "Success"),
        (Tag::warning(), "Warning"),
        (Tag::info(), "Info"),
    ]
}

/// One labelled row: the label in a fixed column, the tags after it.
fn row(label: &'static str, tags: impl IntoIterator<Item = Tag>, cx: &App) -> Div {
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
        .child(h_flex().gap_2().children(tags))
}

impl Render for TagVariants {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row(
                    "Filled",
                    variants().map(|(tag, label)| tag.child(label)),
                    cx,
                ))
                .child(row(
                    "Outline",
                    variants().map(|(tag, label)| tag.outline().child(label)),
                    cx,
                ))
                .child(row(
                    "Sizes",
                    [
                        Tag::primary().small().child("Small"),
                        Tag::primary().child("Medium"),
                    ],
                    cx,
                ))
                .child(row(
                    "Pill",
                    [
                        Tag::success().rounded_full().child("Active"),
                        Tag::secondary().rounded_full().child("Draft"),
                        Tag::danger().outline().rounded_full().child("Blocked"),
                    ],
                    cx,
                )),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| TagVariants).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "tag-variants",
        title: "Tag variants",
        kind: ShowcaseKind::Component,
        component: Some("Tag"),
        size: (596, 196),
        source: include_str!("tag_variants.rs"),
        build,
    }
}
