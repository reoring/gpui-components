//! The Kit `Kbd`: single keys, chords written the platform's way (`secondary` is ⌘ on macOS and
//! Ctrl elsewhere), the outline style, and the bare text form inside a sentence. Click the last
//! box, then press a key: it shows that keystroke. Tab is the exception: it moves the focus on, as
//! everywhere else in the window, so the box never traps the keyboard.

use gc_showcase::gpui_kit::component::kbd::Kbd;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, StyledExt as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, FocusHandle, InteractiveElement as _, IntoElement,
    KeyDownEvent, Keystroke, MouseButton, ParentElement as _, Render, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

struct KbdKeys {
    focus: FocusHandle,
    /// The last keystroke pressed in the capture box.
    pressed: Option<Keystroke>,
}

/// A `Kbd` for a keystroke written in GPUI's keymap syntax, e.g. `secondary-shift-p`;
/// `secondary` is resolved for the host the application runs on.
fn kbd(source: &str, cx: &App) -> Kbd {
    Kbd::new(Keystroke::parse_with_os(source, cx.platform_info().os).expect("a valid keystroke"))
}

/// One labelled row: the caption in a fixed column, the content after it.
fn row(caption: &'static str, content: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .gap_4()
        .h_8()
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

impl Render for KbdKeys {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let focused = self.focus.is_focused(window);
        let capture = div()
            .id("capture")
            .track_focus(&self.focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| window.focus(&this.focus, cx)),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                this.pressed = Some(event.keystroke.clone());
                cx.stop_propagation();
                cx.notify();
            }))
            .h_flex()
            .gap_2()
            .px_3()
            .h_8()
            .w_72()
            .border_1()
            .border_color(if focused { theme.ring } else { theme.border })
            .rounded(theme.radius)
            .text_sm()
            .text_color(theme.muted_foreground)
            .child(match &self.pressed {
                Some(keystroke) => Kbd::new(keystroke.clone()).into_any_element(),
                None if focused => "Press a key".into_any_element(),
                None => "Click here, then press a key".into_any_element(),
            });
        stage(cx).child(
            v_flex()
                .gap_2()
                .child(row(
                    "Keys",
                    h_flex()
                        .gap_2()
                        .child(kbd("enter", cx))
                        .child(kbd("escape", cx))
                        .child(kbd("tab", cx))
                        .child(kbd("up", cx))
                        .child(kbd("space", cx)),
                    cx,
                ))
                .child(row(
                    "Chords",
                    h_flex()
                        .gap_2()
                        .child(kbd("secondary-k", cx))
                        .child(kbd("secondary-shift-p", cx))
                        .child(kbd("ctrl-alt-delete", cx)),
                    cx,
                ))
                .child(row(
                    "Outline",
                    h_flex()
                        .gap_2()
                        .child(kbd("secondary-s", cx).outline())
                        .child(kbd("secondary-z", cx).outline()),
                    cx,
                ))
                .child(row(
                    "In text",
                    h_flex()
                        .gap_1()
                        .text_sm()
                        .child("Save with")
                        .child(kbd("secondary-s", cx).appearance(false))
                        .child("and undo with")
                        .child(kbd("secondary-z", cx).appearance(false)),
                    cx,
                ))
                .child(row("Pressed", capture, cx)),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| KbdKeys {
        focus: cx.focus_handle(),
        pressed: None,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "kbd-keys",
        title: "Kbd keys",
        subject: Subject::Component("Kbd"),
        size: (460, 250),
        source: include_str!("kbd_keys.rs"),
        build,
    }
}
