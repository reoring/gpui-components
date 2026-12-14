//! Form dialog: a Kit dialog with labelled rows — a text input, a dropdown and a text area — a
//! line saying what still keeps the form from being sent, and Cancel beside a primary action that
//! stays disabled until the form is valid. Enter sends from any field unless a button has focus.
//!
//! The example form invites someone to a workspace: [`Invitation`] is both what the dialog starts
//! from and what it sends. [`open_invite_dialog`] creates the fields, opens the dialog and calls
//! back with the edited values when the primary action runs. The callback accepts them (`Ok`: the
//! dialog closes) or returns the message to show (`Err`: the dialog stays open with everything
//! typed kept, so the input can be corrected). A concrete example to rewrite, not a form framework.
//!
//! # Use
//!
//! ```ignore
//! let workspace = self.workspace.clone(); // an Entity whose `invite` returns Result<(), SharedString>
//! open_invite_dialog(Invitation::default(), window, cx, move |invitation, _, cx| {
//!     workspace.update(cx, |workspace, cx| workspace.invite(invitation, cx))
//! });
//! ```
//!
//! Open it from an event handler or a `window.defer` callback, not while the window is being
//! built: the Kit's `Root` must already wrap the window's view (`gpui_kit::open_window` sets it up).
//! Focus what the dialog should return to before calling. `false` (and no dialog) while another
//! dialog is open.
//!
//! # Look
//!
//! - Each row is its label over its control; the fields are named by their labels for assistive
//!   technology, and the role button by its label and the chosen role.
//! - Under the rows, one line says what keeps the form from being sent, in the muted colour,
//!   read as a status: the disabled primary action is never left unexplained. A message the
//!   callback returned replaces it in the danger colour after a warning sign, read as an alert,
//!   until the values change.
//! - In a window narrower than `WIDTH` the Kit narrows the dialog; the rows take its width and
//!   the buttons wrap onto another row, still on the trailing edge.
//!
//! # Adapt
//!
//! - [`Invitation`]: the form's values; `Draft` holds one Kit input state per text field.
//! - `problem`: what makes the values unsendable, worded for the user; `None` enables the primary
//!   action.
//! - The rows in the dialog builder: one `form_row(label, control)` each; `ROLES` are the
//!   dropdown's choices (value, label).
//! - `TITLE`, `SEND`, `CANCEL`, the labels, the placeholders, `REFUSED` and `WIDTH`.
//!
//! # Keys
//!
//! - Enter in the email field or the message sends when the form is valid (the message's
//!   Shift+Enter is a new line); with Cancel or the primary button focused, Enter activates that
//!   button instead, and on the role button it opens the role menu: it never sends from there.
//! - Escape, the close button and a click outside cancel.
//! - The email field has the focus when the dialog opens; every way out returns the focus to what
//!   had it before.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Sizable as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::{
    App, AppContext as _, Div, Entity, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    div, px,
};

const WIDTH: f32 = 460.;
const TITLE: &str = "Invite to workspace";
const SEND: &str = "Send invite";
const CANCEL: &str = "Cancel";
const EMAIL: &str = "Email";
const ROLE: &str = "Role";
const MESSAGE: &str = "Message";
const EMAIL_PLACEHOLDER: &str = "name@example.com";
const MESSAGE_PLACEHOLDER: &str = "Add a note (Enter sends, Shift+Enter starts a new line)";
const CHOOSE_ROLE: &str = "Choose a role";
/// The sign before a message the callback returned.
const REFUSED: IconName = IconName::CircleAlert;
const ROLES: [(&str, &str); 3] = [
    ("viewer", "Viewer"),
    ("editor", "Editor"),
    ("admin", "Admin"),
];

/// The form's values.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Invitation {
    pub email: SharedString,
    /// A value of `ROLES`; empty until one is chosen.
    pub role: SharedString,
    /// Optional note for the invitee.
    pub message: SharedString,
}

/// The dialog's state while it is open.
struct Draft {
    email: Entity<InputState>,
    role: SharedString,
    message: Entity<TextareaState>,
    /// The values the callback refused last, and its message: shown while the values are unchanged.
    refused: Option<(Invitation, SharedString)>,
}

impl Draft {
    fn invitation(&self, cx: &App) -> Invitation {
        Invitation {
            email: self.email.read(cx).value().trim().to_owned().into(),
            role: self.role.clone(),
            message: self.message.read(cx).value().trim().to_owned().into(),
        }
    }
}

/// What keeps `invitation` from being sent, as the dialog says it; `None` when it can be sent.
fn problem(invitation: &Invitation) -> Option<&'static str> {
    if invitation.email.is_empty() {
        Some("Enter the email address to invite.")
    } else if !is_email(&invitation.email) {
        Some("Enter a complete email address, like name@example.com.")
    } else if !ROLES
        .iter()
        .any(|&(value, _)| value == invitation.role.as_ref())
    {
        Some("Choose a role.")
    } else {
        None
    }
}

/// Whether `text` looks like one email address: one `@` with text before it, and a dotted domain
/// after it, without whitespace.
fn is_email(text: &str) -> bool {
    let Some((local, domain)) = text.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.contains('@')
        && !text.chars().any(char::is_whitespace)
        && domain.split_once('.').is_some_and(|(name, rest)| {
            !name.is_empty() && !rest.is_empty() && !rest.ends_with('.')
        })
}

/// The line under the rows: what the person reads about sending.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Note {
    /// What still keeps the form from being sent.
    Problem(&'static str),
    /// What the callback answered for these very values.
    Refused(SharedString),
}

/// The line under the rows for `invitation`: the callback's message while the values are the ones
/// it refused, else the form's problem; `None` when the form can be sent.
fn note(invitation: &Invitation, refused: Option<&(Invitation, SharedString)>) -> Option<Note> {
    match refused {
        Some((values, message)) if values == invitation => Some(Note::Refused(message.clone())),
        _ => problem(invitation).map(Note::Problem),
    }
}

/// What has keyboard focus when Enter is pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focused {
    Cancel,
    /// The role button, whose own Enter opens its menu.
    Role,
    /// A field, the primary button or the dialog itself.
    Other,
}

/// What Enter does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Enter {
    Cancel,
    /// Run the primary action; it does nothing while the form has a problem.
    Send,
    /// Leave the key to the focused control.
    PassOn,
}

fn enter(focused: Focused) -> Enter {
    match focused {
        Focused::Cancel => Enter::Cancel,
        Focused::Role => Enter::PassOn,
        Focused::Other => Enter::Send,
    }
}

/// One labelled row.
fn form_row(label: &'static str, control: impl IntoElement) -> Div {
    v_flex()
        .w_full()
        .gap_1()
        .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(label))
        .child(control)
}

/// A button labelled with the chosen role, opening a menu of every role with that one checked.
fn role_dropdown(draft: &Entity<Draft>, role: &SharedString) -> impl IntoElement {
    let label = ROLES
        .iter()
        .find(|&&(value, _)| value == role.as_ref())
        .map_or(CHOOSE_ROLE, |&(_, label)| label);
    let (draft, role) = (draft.clone(), role.clone());
    Button::new("role")
        .outline()
        .small()
        .label(label)
        .accessibility_label(format!("{ROLE}: {label}"))
        .dropdown_caret(true)
        .dropdown_menu(move |menu, _, _| {
            ROLES.iter().fold(menu, |menu, &(value, label)| {
                let draft = draft.clone();
                menu.item(
                    PopupMenuItem::new(label)
                        .checked(role.as_ref() == value)
                        .on_click(move |_, _, cx| {
                            draft.update(cx, |draft, cx| {
                                draft.role = value.into();
                                cx.notify();
                            })
                        }),
                )
            })
        })
}

/// Open the invite dialog filled with `initial`; `on_send` runs with the edited values when the
/// primary action runs on a valid form. `false` (and no dialog) while another dialog is open.
pub fn open_invite_dialog(
    initial: Invitation,
    window: &mut Window,
    cx: &mut App,
    on_send: impl Fn(Invitation, &mut Window, &mut App) -> Result<(), SharedString> + 'static,
) -> bool {
    if window.has_active_dialog(cx) {
        return false;
    }
    let restore_focus = window.focused(cx);
    let refocus = Rc::new(move |window: &mut Window, cx: &mut App| {
        if let Some(handle) = &restore_focus {
            window.focus(handle, cx);
        }
    });
    let close = {
        let refocus = refocus.clone();
        Rc::new(move |window: &mut Window, cx: &mut App| {
            window.close_dialog(cx);
            refocus(window, cx);
        })
    };
    let email = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(EMAIL_PLACEHOLDER)
            .default_value(initial.email.clone())
    });
    let message = cx.new(|cx| {
        TextareaState::new(window, cx)
            .auto_grow(3, 6)
            .submit_on_enter(true)
            .placeholder(MESSAGE_PLACEHOLDER)
            .default_value(initial.message.clone())
    });
    let draft = cx.new(|_| Draft {
        email: email.clone(),
        role: initial.role.clone(),
        message,
        refused: None,
    });
    let send = {
        let (draft, close) = (draft.clone(), close.clone());
        Rc::new(move |window: &mut Window, cx: &mut App| {
            let invitation = draft.read(cx).invitation(cx);
            if problem(&invitation).is_some() {
                return;
            }
            match on_send(invitation.clone(), window, cx) {
                Ok(()) => close(window, cx),
                Err(message) => draft.update(cx, |draft, cx| {
                    draft.refused = Some((invitation, message));
                    cx.notify();
                }),
            }
        })
    };
    // Focus slots of the role button and the footer buttons, so Enter can tell whether one of
    // them has keyboard focus.
    let (role_slot, cancel_slot, send_slot) =
        (cx.focus_handle(), cx.focus_handle(), cx.focus_handle());

    window.open_dialog(cx, move |dialog, _, cx| {
        let state = draft.read(cx);
        let invitation = state.invitation(cx);
        let sendable = problem(&invitation).is_none();
        let theme = cx.theme();
        let note = note(&invitation, state.refused.as_ref()).map(|note| match note {
            Note::Problem(text) => div()
                .id("form-note")
                .role(Role::Status)
                .aria_label(text)
                .text_sm()
                .text_color(theme.muted_foreground)
                .child(text),
            Note::Refused(text) => div()
                .id("form-note")
                .role(Role::Alert)
                .aria_label(text.clone())
                .text_sm()
                .text_color(theme.danger)
                .child(
                    h_flex()
                        .items_start()
                        .gap_2()
                        .child(Icon::new(REFUSED).size_4().flex_none().mt_0p5())
                        .child(div().flex_1().min_w_0().child(text)),
                ),
        });
        let body = v_flex()
            .gap_3()
            .child(form_row(
                EMAIL,
                Input::new(&state.email).small().aria_label(EMAIL),
            ))
            .child(form_row(
                ROLE,
                div()
                    .track_focus(&role_slot)
                    .child(role_dropdown(&draft, &invitation.role)),
            ))
            .child(form_row(
                MESSAGE,
                Textarea::new(&state.message).small().aria_label(MESSAGE),
            ))
            .children(note);

        let (on_cancel, on_send) = (close.clone(), send.clone());
        let cancel = Button::new("form-cancel")
            .label(CANCEL)
            .on_click(move |_, window, cx| on_cancel(window, cx));
        let primary = Button::new("form-send")
            .primary()
            .label(SEND)
            .disabled(!sendable)
            .on_click(move |_, window, cx| on_send(window, cx));
        let (on_enter, enter_close) = (send.clone(), close.clone());
        let (enter_cancel, enter_role) = (cancel_slot.clone(), role_slot.clone());
        let on_escape = refocus.clone();
        dialog
            .w(px(WIDTH))
            // Clear of the Kit's close button, which sits over the title's trailing end.
            .title(div().pr_4().child(TITLE))
            .child(body)
            .footer(
                DialogFooter::new()
                    .flex_wrap()
                    .child(div().track_focus(&cancel_slot).child(cancel))
                    .child(div().track_focus(&send_slot).child(primary)),
            )
            .on_ok(move |_, window, cx| {
                let focused = if enter_cancel.contains_focused(window, cx) {
                    Focused::Cancel
                } else if enter_role.contains_focused(window, cx) {
                    Focused::Role
                } else {
                    Focused::Other
                };
                match enter(focused) {
                    Enter::Cancel => enter_close(window, cx),
                    Enter::Send => on_enter(window, cx),
                    // On to the button's own Enter, which opens its menu.
                    Enter::PassOn => cx.propagate(),
                }
                false
            })
            .on_cancel(move |_, window, cx| {
                // The Kit closes the dialog; only the focus is ours to return.
                on_escape(window, cx);
                true
            })
    });
    email.update(cx, |state, cx| state.focus(window, cx));
    true
}

#[cfg(test)]
mod tests {
    use super::{Enter, Focused, Invitation, Note, enter, note, problem};

    fn invitation(email: &str, role: &str) -> Invitation {
        Invitation {
            email: email.to_owned().into(),
            role: role.to_owned().into(),
            message: "".into(),
        }
    }

    #[test]
    fn the_form_is_valid_with_an_email_address_and_a_known_role() {
        assert_eq!(problem(&invitation("ada@example.com", "editor")), None);
        assert!(problem(&invitation("ada@mail.example.org", "viewer")).is_none());
        assert!(problem(&invitation("ada@example.com", "")).is_some());
        assert!(problem(&invitation("ada@example.com", "owner")).is_some());
    }

    #[test]
    fn incomplete_email_addresses_are_refused() {
        for email in [
            "",
            "ada",
            "@example.com",
            "ada@",
            "ada@example",
            "ada@.com",
            "ada@example.",
            "ada@@example.com",
            "ada lovelace@example.com",
        ] {
            assert!(problem(&invitation(email, "editor")).is_some(), "{email:?}");
        }
    }

    #[test]
    fn a_refusal_shows_while_its_values_are_unchanged_then_the_problem_returns() {
        let sent = invitation("ada@example.com", "editor");
        let refused = (sent.clone(), "Ada is already a member.".into());
        assert_eq!(
            note(&sent, Some(&refused)),
            Some(Note::Refused("Ada is already a member.".into()))
        );
        // Edited after the refusal: valid again, then with a problem of its own.
        assert_eq!(
            note(&invitation("grace@example.com", "editor"), Some(&refused)),
            None
        );
        assert!(matches!(
            note(&invitation("grace@", "editor"), Some(&refused)),
            Some(Note::Problem(_))
        ));
        assert_eq!(note(&sent, None), None);
    }

    #[test]
    fn enter_never_sends_from_cancel_or_the_role_button() {
        assert_eq!(enter(Focused::Cancel), Enter::Cancel);
        assert_eq!(enter(Focused::Role), Enter::PassOn);
        assert_eq!(enter(Focused::Other), Enter::Send);
    }
}
