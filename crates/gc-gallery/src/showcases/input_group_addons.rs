//! A Kit `InputGroup`: one frame around a text control and its addons. Text addons on both
//! sides; an icon and a button that shows or hides a password; a textarea with a footer of
//! helper text and a send button; an email field the view validates on every edit (invalid
//! frame plus an error line); and a disabled group, whose buttons are disabled with it. The
//! window leaves room for the note at its four-row limit.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::button::ButtonVariants as _;
use gc_showcase::gpui_kit::component::input::{
    Input, InputEvent, InputGroup, InputGroupAddon, InputGroupAddonAlignment, InputGroupButton,
    InputGroupText, InputState, Textarea, TextareaState,
};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Icon, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const LIMIT: usize = 140;

struct InputGroupAddons {
    site: Entity<InputState>,
    password: Entity<InputState>,
    masked: bool,
    note: Entity<TextareaState>,
    sent: usize,
    email: Entity<InputState>,
    disabled: Entity<InputState>,
}

impl InputGroupAddons {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut input = |value: &'static str, masked: bool| {
            cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(value)
                    .masked(masked)
            })
        };
        let site = input("gpui-kit", false);
        let password = input("correct horse", true);
        let email = input("ada@example", false);
        let disabled = input("main", false);
        let note = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 4)
                .placeholder("Leave a note for the reviewer")
                .default_value("Looks good to me.")
        });
        // Recount the note and revalidate the email on every edit.
        cx.subscribe(&note, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        cx.subscribe(&email, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        Self {
            site,
            password,
            masked: true,
            note,
            sent: 0,
            email,
            disabled,
        }
    }
}

/// Whether `text` looks like a full email address: something, `@`, a domain with a dot.
fn is_email(text: &str) -> bool {
    text.split_once('@').is_some_and(|(name, domain)| {
        !name.is_empty()
            && domain
                .split_once('.')
                .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
    })
}

/// An addon on one side of the control.
fn addon(id: &'static str, align: InputGroupAddonAlignment) -> InputGroupAddon {
    InputGroupAddon::new(id).align(align)
}

/// One labelled row: the label in a fixed column, the group after it.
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

impl Render for InputGroupAddons {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use InputGroupAddonAlignment::{BlockEnd, InlineEnd, InlineStart};

        let theme = cx.theme();
        let (muted, danger) = (theme.muted_foreground, theme.danger);
        let count = self.note.read(cx).value().chars().count();
        let email_ok = is_email(&self.email.read(cx).value());
        let footer_text = if self.sent == 0 {
            format!("{count} / {LIMIT}")
        } else {
            format!("{count} / {LIMIT} · {} sent", self.sent)
        };

        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row(
                    "Text",
                    InputGroup::new("site")
                        .input(Input::new(&self.site).aria_label("Site name"))
                        .addon(
                            addon("scheme", InlineStart)
                                .child(InputGroupText::new().child("https://")),
                        )
                        .addon(addon("tld", InlineEnd).child(InputGroupText::new().child(".dev"))),
                    cx,
                ))
                .child(row(
                    "Icon, button",
                    InputGroup::new("password")
                        .input(Input::new(&self.password).aria_label("Password"))
                        .addon(addon("lock", InlineStart).child(Icon::new(IconName::Lock)))
                        .addon(
                            addon("reveal", InlineEnd).child(
                                InputGroupButton::new("reveal")
                                    .icon(if self.masked {
                                        IconName::Eye
                                    } else {
                                        IconName::EyeOff
                                    })
                                    .accessibility_label(if self.masked {
                                        "Show password"
                                    } else {
                                        "Hide password"
                                    })
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.masked = !this.masked;
                                        let masked = this.masked;
                                        this.password.update(cx, |state, cx| {
                                            state.set_masked(masked, window, cx)
                                        });
                                        cx.notify();
                                    })),
                            ),
                        ),
                    cx,
                ))
                .child(row(
                    "Footer",
                    InputGroup::new("note")
                        .input(Textarea::new(&self.note).aria_label("Note"))
                        .addon(
                            addon("footer", BlockEnd)
                                .child(InputGroupText::new().flex_1().child(footer_text))
                                .child(
                                    InputGroupButton::new("send")
                                        .primary()
                                        .label("Send")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.sent += 1;
                                            this.note.update(cx, |state, cx| {
                                                state.set_value("", window, cx)
                                            });
                                            cx.notify();
                                        })),
                                ),
                        ),
                    cx,
                ))
                .child(row(
                    "Invalid",
                    v_flex()
                        .gap_1()
                        .child(
                            InputGroup::new("email")
                                .invalid(!email_ok)
                                .input(Input::new(&self.email).aria_label("Email"))
                                .addon(addon("at", InlineStart).child(Icon::new(IconName::AtSign))),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(if email_ok { muted } else { danger })
                                .child(if email_ok {
                                    "Looks like an address"
                                } else {
                                    "Enter a full address, like ada@example.com"
                                }),
                        ),
                    cx,
                ))
                .child(row(
                    "Disabled",
                    InputGroup::new("branch")
                        .disabled(true)
                        .input(Input::new(&self.disabled).aria_label("Branch"))
                        .addon(
                            addon("branch-label", InlineStart)
                                .child(InputGroupText::new().child("Branch")),
                        )
                        .addon(
                            addon("copy", InlineEnd).child(
                                InputGroupButton::new("copy")
                                    .icon(IconName::Copy)
                                    .accessibility_label("Copy"),
                            ),
                        ),
                    cx,
                )),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| InputGroupAddons::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "input-group-addons",
        title: "Input group",
        subject: Subject::Component("InputGroup"),
        size: (480, 408),
        source: include_str!("input_group_addons.rs"),
        build,
    }
}
