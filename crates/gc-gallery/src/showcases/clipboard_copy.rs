//! The Kit `Clipboard` copy button next to the text it copies: a fixed `value`, a value computed
//! when clicked (`value_fn`, here the invite link for the selected role), and the small, medium
//! and large sizes (a `Clipboard` is extra small unless sized). Clicking writes the system
//! clipboard, swaps the icon for a check for two seconds and calls `on_copied`, which the line
//! at the bottom reports.

use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::clipboard::Clipboard;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Selectable as _, Sizable as _, Size, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const ROLES: [&str; 2] = ["viewer", "editor"];

struct ClipboardCopy {
    /// Index into `ROLES` of the invite link's role.
    role: usize,
    last_copied: Option<SharedString>,
}

/// The invite link for a role; `value_fn` builds it when the button is clicked.
fn invite_link(role: &str) -> SharedString {
    format!("https://example.com/join?role={role}").into()
}

/// One labelled row: the caption in a fixed column, the content after it.
fn row(caption: &'static str, content: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .gap_4()
        .child(
            div()
                .w_20()
                .flex_none()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(caption),
        )
        .child(content)
}

/// Monospaced text in a muted field, as copyable values usually sit.
fn field(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .px_2()
        .py_1()
        .rounded(cx.theme().radius)
        .bg(cx.theme().muted)
        .font_family(cx.theme().mono_font_family.clone())
        .text_sm()
        .child(text.into())
}

impl Render for ClipboardCopy {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity().downgrade();
        let on_copied = move |value: SharedString, _: &mut Window, cx: &mut App| {
            view.update(cx, |this, cx| {
                this.last_copied = Some(value);
                cx.notify();
            })
            .ok();
        };
        let role = ROLES[self.role];
        let status: SharedString = match &self.last_copied {
            Some(value) => format!("Copied: {value}").into(),
            None => "Nothing copied yet.".into(),
        };
        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row(
                    "Value",
                    h_flex()
                        .gap_1()
                        .child(field("cargo add gpui-kit", cx))
                        .child(
                            Clipboard::new("command")
                                .value("cargo add gpui-kit")
                                .tooltip("Copy command")
                                .on_copied(on_copied.clone()),
                        ),
                    cx,
                ))
                .child(row(
                    "Computed",
                    h_flex()
                        .gap_1()
                        .child(field(invite_link(role), cx))
                        .child(
                            Clipboard::new("invite")
                                .value_fn(move |_, _| invite_link(role))
                                .tooltip("Copy link")
                                .on_copied(on_copied.clone()),
                        )
                        .children(ROLES.iter().enumerate().map(|(ix, name)| {
                            Button::new(("role", ix))
                                .xsmall()
                                .ghost()
                                .label(*name)
                                .selected(ix == self.role)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.role = ix;
                                    cx.notify();
                                }))
                        })),
                    cx,
                ))
                .child(row(
                    "Sizes",
                    h_flex()
                        .gap_2()
                        .child(field("A1B2-C3D4", cx))
                        .child(
                            Clipboard::new("small")
                                .small()
                                .value("A1B2-C3D4")
                                .on_copied(on_copied.clone()),
                        )
                        .child(
                            Clipboard::new("medium")
                                .with_size(Size::Medium)
                                .value("A1B2-C3D4")
                                .on_copied(on_copied.clone()),
                        )
                        .child(
                            Clipboard::new("large")
                                .large()
                                .value("A1B2-C3D4")
                                .on_copied(on_copied),
                        ),
                    cx,
                ))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(status),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| ClipboardCopy {
        role: 0,
        last_copied: None,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "clipboard-copy",
        title: "Clipboard copy button",
        subject: Subject::Component("Clipboard"),
        size: (640, 210),
        source: include_str!("clipboard_copy.rs"),
        build,
    }
}
