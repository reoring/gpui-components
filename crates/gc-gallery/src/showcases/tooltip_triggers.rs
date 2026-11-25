//! The Kit `Tooltip` on its triggers: toolbar buttons (`Button::tooltip`, each also toggles), a
//! Save button whose tooltip shows its shortcut, and a plain element with rich tooltip content
//! (`Tooltip::element` through GPUI's `tooltip`). Tooltips open only on hover, so a still render
//! cannot show one open; the last row draws `Tooltip` views in place to show what a hover shows.

use gc_showcase::gpui_kit::assets::IconName as Lucide;
use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::kbd::Kbd;
use gc_showcase::gpui_kit::component::tooltip::Tooltip;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, IconName, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, Entity, FontWeight, InteractiveElement as _,
    IntoElement, Keystroke, ParentElement as _, Render, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

/// The shortcut the Save button's tooltip names.
fn save_key() -> Kbd {
    Kbd::new(Keystroke::parse("secondary-s").expect("a valid keystroke"))
}

/// The rich tooltip of the storage meter.
fn storage_tooltip() -> Tooltip {
    Tooltip::element(|_, cx| {
        v_flex()
            .py_1()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Storage"))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("7.2 of 10 GB used"),
            )
    })
}

struct TooltipTriggers {
    /// Bold, italic, underline.
    styles: [bool; 3],
    saves: usize,
    /// Tooltip views drawn in place, made once in `build`.
    previews: Vec<Entity<Tooltip>>,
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

impl Render for TooltipTriggers {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let toolbar = [
            (Lucide::Bold, "Bold"),
            (Lucide::Italic, "Italic"),
            (Lucide::Underline, "Underline"),
        ]
        .into_iter()
        .enumerate()
        .map(|(ix, (icon, tip))| {
            Button::new(("style", ix))
                .ghost()
                .icon(icon)
                .tooltip(tip)
                .selected(self.styles[ix])
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.styles[ix] = !this.styles[ix];
                    cx.notify();
                }))
        })
        .collect::<Vec<_>>();
        let saved = match self.saves {
            0 => "Not saved yet".to_owned(),
            n => format!("Saved {n}×"),
        };
        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row("Buttons", h_flex().gap_1().children(toolbar), cx))
                .child(row(
                    "With a key",
                    h_flex()
                        .gap_3()
                        .child(
                            // `Button::tooltip_with_action` shows the key bound to an action;
                            // a key with no action goes on a wrapper through GPUI's `tooltip`.
                            div()
                                .id("save-tip")
                                .tooltip(|window, cx| {
                                    Tooltip::new("Save")
                                        .key_binding(Some(save_key()))
                                        .build(window, cx)
                                })
                                .child(
                                    Button::new("save")
                                        .outline()
                                        .small()
                                        .icon(IconName::Check)
                                        .label("Save")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.saves += 1;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(saved),
                        ),
                    cx,
                ))
                .child(row(
                    "Any element",
                    div()
                        .id("storage")
                        .tooltip(|window, cx| storage_tooltip().build(window, cx))
                        .px_2()
                        .py_1()
                        .rounded(cx.theme().radius)
                        .bg(cx.theme().muted)
                        .text_sm()
                        .child("Storage 72%"),
                    cx,
                ))
                .child(row(
                    "Preview",
                    h_flex().children(self.previews.iter().cloned()),
                    cx,
                )),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    let previews = vec![
        cx.new(|_| Tooltip::new("Bold")),
        cx.new(|_| Tooltip::new("Save").key_binding(Some(save_key()))),
        cx.new(|_| storage_tooltip()),
    ];
    cx.new(|_| TooltipTriggers {
        styles: [true, false, false],
        saves: 0,
        previews,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "tooltip-triggers",
        title: "Tooltip triggers",
        subject: Subject::Component("Tooltip"),
        size: (560, 260),
        source: include_str!("tooltip_triggers.rs"),
        build,
    }
}
