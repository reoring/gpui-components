//! Every way to dress a Kit `Button`: the colour variants, the quiet styles, the four sizes, the
//! disabled and loading states, and buttons carrying an icon. Each row is labelled with what it
//! shows, so the first frame is a complete reference sheet.

use gc_contract::ShowcaseKind;
use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, stage};

struct ButtonVariants;

/// One labelled row: the label in a fixed column, the buttons after it.
fn row(label: &'static str, buttons: impl IntoIterator<Item = Button>, cx: &App) -> Div {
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
        .child(h_flex().gap_3().children(buttons))
}

impl Render for ButtonVariants {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row(
                    "Variants",
                    [
                        Button::new("default").label("Default"),
                        Button::new("primary").primary().label("Primary"),
                        Button::new("secondary").secondary().label("Secondary"),
                        Button::new("danger").danger().label("Danger"),
                        Button::new("success").success().label("Success"),
                        Button::new("warning").warning().label("Warning"),
                        Button::new("info").info().label("Info"),
                    ],
                    cx,
                ))
                .child(row(
                    "Styles",
                    [
                        Button::new("outline").outline().label("Outline"),
                        Button::new("ghost").ghost().label("Ghost"),
                        Button::new("link").link().label("Link"),
                        Button::new("text").text().label("Text"),
                    ],
                    cx,
                ))
                .child(row(
                    "Sizes",
                    [
                        Button::new("xsmall").primary().xsmall().label("XSmall"),
                        Button::new("small").primary().small().label("Small"),
                        Button::new("medium").primary().label("Medium"),
                        Button::new("large").primary().large().label("Large"),
                    ],
                    cx,
                ))
                .child(row(
                    "States",
                    [
                        Button::new("disabled").label("Disabled").disabled(true),
                        Button::new("disabled-primary")
                            .primary()
                            .label("Disabled")
                            .disabled(true),
                        // `loading` swaps the button's icon for a spinner; without an icon
                        // the button only dims.
                        Button::new("loading")
                            .primary()
                            .icon(IconName::Check)
                            .label("Saving")
                            .loading(true),
                        Button::new("selected")
                            .outline()
                            .label("Selected")
                            .selected(true),
                    ],
                    cx,
                ))
                .child(row(
                    "With icon",
                    [
                        Button::new("new")
                            .primary()
                            .icon(IconName::Plus)
                            .label("New file"),
                        Button::new("copy")
                            .outline()
                            .icon(IconName::Copy)
                            .label("Copy"),
                        Button::new("menu")
                            .outline()
                            .label("Options")
                            .dropdown_caret(true),
                        Button::new("search").outline().icon(IconName::Search),
                        Button::new("settings").ghost().icon(IconName::Settings),
                    ],
                    cx,
                )),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| ButtonVariants).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "button-variants",
        title: "Button variants",
        kind: ShowcaseKind::Component,
        component: Some("Button"),
        size: (740, 272),
        source: include_str!("button_variants.rs"),
        build,
    }
}
