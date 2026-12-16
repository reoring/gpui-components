//! Reading-view containers. Children are already rendered, so a host can mix Markdown
//! with application controls without converting its document into a second tree.

use gpui_kit::assets;
use gpui_kit::component::collapsible::Collapsible;
use gpui_kit::component::{Icon, IconName, Sizable as _, Theme, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Div, FontWeight, Hsla, div, px};

/// A vertical group that can shrink within a callout or column.
pub fn stack(children: impl IntoIterator<Item = AnyElement>) -> Div {
    v_flex().w_full().min_w_0().gap_3().children(children)
}

/// Side-by-side stacks. A zero basis keeps the widths proportional to their weights
/// regardless of content. Zero weight has the same width as one.
pub fn columns(columns: impl IntoIterator<Item = (u32, Div)>) -> AnyElement {
    h_flex()
        .w_full()
        .items_start()
        .gap_4()
        .children(
            columns
                .into_iter()
                .map(|(weight, body)| body.flex_basis(px(0.)).flex_grow(weight.max(1) as f32)),
        )
        .into_any_element()
}

/// A tinted Kit symbol or a literal text icon in its original colours.
pub enum CalloutIcon<'a> {
    Symbol(assets::IconName),
    Text(&'a str),
}

/// A bordered box with an optional icon beside the body. No tint uses a neutral surface.
pub fn callout(
    theme: &Theme,
    icon: Option<CalloutIcon<'_>>,
    tint: Option<Hsla>,
    body: Div,
) -> AnyElement {
    let (background, border) = match tint {
        Some(tint) => (tint.opacity(0.12), tint.opacity(0.5)),
        None => (theme.muted.opacity(0.6), theme.border),
    };
    h_flex()
        .w_full()
        .items_start()
        .gap_3()
        .px_4()
        .py_3()
        .bg(background)
        .border_1()
        .border_color(border)
        .rounded(theme.radius)
        .when_some(icon, |this, icon| {
            let slot = div().flex_shrink_0();
            this.child(match icon {
                CalloutIcon::Symbol(name) => slot
                    .pt(px(2.))
                    .child(Icon::new(name).text_color(tint.unwrap_or(theme.foreground))),
                CalloutIcon::Text(text) => slot.text_lg().child(text.to_owned()),
            })
        })
        .child(body.flex_1())
        .into_any_element()
}

/// A nested document. `link` attaches the host's identity and navigation to the header.
pub fn embed<H: IntoElement>(
    theme: &Theme,
    title: &str,
    body: Div,
    link: impl FnOnce(Div) -> H,
) -> AnyElement {
    let header = h_flex()
        .gap_1p5()
        .text_sm()
        .text_color(theme.link)
        .cursor_pointer()
        .hover(|style| style.underline())
        .child(Icon::new(IconName::File).small())
        .child(title.to_owned());
    v_flex()
        .w_full()
        .gap_2()
        .pl_4()
        .pr_3()
        .py_2()
        .border_l_2()
        .border_color(theme.primary.opacity(0.6))
        .bg(theme.muted.opacity(0.3))
        .rounded(theme.radius)
        .child(link(header))
        .child(body)
        .into_any_element()
}

/// A disclosure. Supply `None` instead of building the body while collapsed. The host
/// decorates the header, so it can also display a non-interactive disclosure.
pub fn toggle<H: IntoElement>(
    theme: &Theme,
    title: Option<&str>,
    body: Option<Div>,
    decorate: impl FnOnce(Div) -> H,
) -> AnyElement {
    let open = body.is_some();
    let header = h_flex()
        .gap_1()
        .px_1()
        .rounded(theme.radius)
        .child(
            Icon::new(if open {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            })
            .small()
            .text_color(theme.muted_foreground),
        )
        .child(match title {
            Some(title) => div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_owned()),
            None => div().text_color(theme.muted_foreground).child("Toggle"),
        });
    let mut block = Collapsible::new()
        .open(open)
        .gap_2()
        .child(decorate(header));
    if let Some(body) = body {
        block = block.content(body.pl_6());
    }
    block.into_any_element()
}

/// A labelled frame for a block with no more specific presentation.
pub fn frame(theme: &Theme, label: String, body: Div) -> AnyElement {
    v_flex()
        .w_full()
        .gap_2()
        .px_3()
        .py_2()
        .border_1()
        .border_color(theme.border)
        .rounded(theme.radius)
        .child(
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(label),
        )
        .child(body)
        .into_any_element()
}
