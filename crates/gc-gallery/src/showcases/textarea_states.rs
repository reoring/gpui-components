//! A Kit `Textarea` in its common states: one that grows with its text between one and four
//! rows (with a live character count), an empty one with a placeholder, a read-only one and a
//! disabled one. Each textarea owns a `TextareaState` entity, created once and kept across
//! renders; type into the first to watch it grow. The window is tall enough for the first one at
//! four rows, so growing never pushes the disabled one out of view.

use gc_showcase::gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const LIMIT: usize = 280;

struct TextareaStates {
    growing: Entity<TextareaState>,
    empty: Entity<TextareaState>,
    readonly: Entity<TextareaState>,
    disabled: Entity<TextareaState>,
}

impl TextareaStates {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut textarea = |min_rows: usize, placeholder: &'static str, value: &'static str| {
            cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(min_rows, 4)
                    .placeholder(placeholder)
                    .default_value(value)
            })
        };
        let growing = textarea(
            1,
            "Write a reply",
            "Thanks for the review!\nI moved the parser into its own crate.",
        );
        let empty = textarea(3, "Describe the change", "");
        let readonly = textarea(
            2,
            "",
            "Release notes are generated from merged pull requests.",
        );
        let disabled = textarea(2, "", "Comments are closed on archived threads.");
        // Recount characters on every edit.
        cx.subscribe(&growing, |_, _, event: &InputEvent, cx| {
            if let InputEvent::Change = event {
                cx.notify();
            }
        })
        .detach();
        Self {
            growing,
            empty,
            readonly,
            disabled,
        }
    }
}

/// One labelled row: the label in a fixed column, the content after it.
fn row(label: &'static str, content: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .items_start()
        .gap_4()
        .child(
            div()
                .w_24()
                .flex_none()
                .pt_1p5()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .child(div().w_80().child(content))
}

impl Render for TextareaStates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.growing.read(cx).value().chars().count();
        let theme = cx.theme();
        let count_color = if count > LIMIT {
            theme.danger
        } else {
            theme.muted_foreground
        };
        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row(
                    "Auto-grow",
                    v_flex()
                        .gap_1()
                        .child(Textarea::new(&self.growing).aria_label("Reply"))
                        .child(
                            div()
                                .text_xs()
                                .text_color(count_color)
                                .child(format!("{count} / {LIMIT}")),
                        ),
                    cx,
                ))
                .child(row(
                    "Placeholder",
                    Textarea::new(&self.empty).aria_label("Description"),
                    cx,
                ))
                .child(row(
                    "Read-only",
                    Textarea::new(&self.readonly)
                        .readonly(true)
                        .aria_label("Release notes"),
                    cx,
                ))
                .child(row(
                    "Disabled",
                    Textarea::new(&self.disabled)
                        .disabled(true)
                        .aria_label("Comment"),
                    cx,
                )),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| TextareaStates::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "textarea-states",
        title: "Textarea",
        subject: Subject::Component("Textarea"),
        size: (480, 416),
        source: include_str!("textarea_states.rs"),
        build,
    }
}
