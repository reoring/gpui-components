//! Confirm dialog: Kit dialogs that ask one question and report the answer as a plain choice —
//! Save / Don't Save / Cancel before unsaved changes are lost, Cancel / a danger button before
//! something is destroyed, and a one-button notice.
//!
//! Each function opens a Kit `Dialog` over the window, closes it on any answer, gives the focus
//! back to what had it before the dialog opened, and only then calls back with the choice. What
//! the choice does (saving, deleting, closing) stays with the caller. Dialogs do not stack: while
//! another dialog is open the functions open nothing and return `false`.
//!
//! # Use
//!
//! ```ignore
//! let view = cx.entity().downgrade();
//! let question = Question { title, detail };
//! ask_unsaved_changes(question, window, cx, move |choice, window, cx| {
//!     view.update(cx, |this, cx| match choice {
//!         UnsavedChoice::Save => this.save_and_close(window, cx),
//!         UnsavedChoice::Discard => this.close_without_saving(window, cx),
//!         UnsavedChoice::Cancel => {}
//!     })
//!     .ok();
//! });
//! // A destructive action: the danger button carries its verb.
//! confirm_destructive(question, "Delete".into(), window, cx, move |choice, window, cx| {
//!     if choice == ConfirmChoice::Confirm { /* delete */ }
//! });
//! show_notice(question, window, cx);
//! ```
//!
//! Open them from an event handler or a `window.defer` callback, not while the window is being
//! built: the Kit's `Root` must already wrap the window's view (`gpui_kit::open_window` sets it up).
//! Focus what the answer should return to (an editor, a list) before calling.
//!
//! # Adapt
//!
//! - `SAVE`, `DISCARD`, `CANCEL`, `OK`: the button labels; [`Question`] carries the rest of the
//!   wording, so every call site words its own case.
//! - `WIDTH`: the dialog width.
//! - Another set of answers: a `Copy` choice enum and one `open_choice` call listing its buttons,
//!   the answer Enter gives without a focused button (or `None`) and the answer Escape gives.
//!
//! # Keys
//!
//! - Enter activates the button that has keyboard focus; without one it is Save in the
//!   unsaved-changes dialog and OK in the notice, and nothing in the destructive confirmation: a
//!   destructive action never runs by default.
//! - Escape and the close button answer Cancel (the notice just closes). A click outside the
//!   dialog does nothing.
//! - The dialog takes the focus when it opens; every way out returns it to what had it before.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _};
use gpui_kit::{
    App, FocusHandle, InteractiveElement as _, ParentElement as _, SharedString, Styled as _,
    Window, div, px,
};

const WIDTH: f32 = 420.;
const SAVE: &str = "Save";
const DISCARD: &str = "Don't Save";
const CANCEL: &str = "Cancel";
const OK: &str = "OK";

/// The wording of one dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub title: SharedString,
    /// One or two sentences under the title: what happens, and to what.
    pub detail: SharedString,
}

/// The answer of [`ask_unsaved_changes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnsavedChoice {
    Save,
    /// Don't Save: go ahead and lose the changes.
    Discard,
    /// Cancel, Escape or the close button: do not go ahead.
    Cancel,
}

/// The answer of [`confirm_destructive`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmChoice {
    Confirm,
    /// Cancel, Escape or the close button.
    Cancel,
}

/// Ask Save / Don't Save / Cancel before unsaved changes would be lost; Enter saves. `false` (and
/// no dialog) while another dialog is open.
pub fn ask_unsaved_changes(
    question: Question,
    window: &mut Window,
    cx: &mut App,
    on_choice: impl Fn(UnsavedChoice, &mut Window, &mut App) + 'static,
) -> bool {
    let buttons = [
        (UnsavedChoice::Cancel, CANCEL.into(), ButtonVariant::Default),
        (
            UnsavedChoice::Discard,
            DISCARD.into(),
            ButtonVariant::Danger,
        ),
        (UnsavedChoice::Save, SAVE.into(), ButtonVariant::Primary),
    ];
    let answers = Answers {
        buttons: buttons.into(),
        enter: Some(UnsavedChoice::Save),
        escape: UnsavedChoice::Cancel,
    };
    open_choice(question, answers, window, cx, on_choice)
}

/// Ask Cancel / `confirm` (a danger button) before a destructive action; Enter only activates the
/// focused button. `false` (and no dialog) while another dialog is open.
pub fn confirm_destructive(
    question: Question,
    confirm: SharedString,
    window: &mut Window,
    cx: &mut App,
    on_choice: impl Fn(ConfirmChoice, &mut Window, &mut App) + 'static,
) -> bool {
    let buttons = [
        (ConfirmChoice::Cancel, CANCEL.into(), ButtonVariant::Default),
        (ConfirmChoice::Confirm, confirm, ButtonVariant::Danger),
    ];
    let answers = Answers {
        buttons: buttons.into(),
        enter: None,
        escape: ConfirmChoice::Cancel,
    };
    open_choice(question, answers, window, cx, on_choice)
}

/// Tell the user something with a single OK button (an About box, a finished task). `false` (and
/// no dialog) while another dialog is open.
pub fn show_notice(question: Question, window: &mut Window, cx: &mut App) -> bool {
    let answers = Answers {
        buttons: [((), OK.into(), ButtonVariant::Primary)].into(),
        enter: Some(()),
        escape: (),
    };
    open_choice(question, answers, window, cx, |_, _, _| {})
}

/// The answers of one dialog: `buttons` (choice, label, variant) in footer order; what Enter
/// gives when no button has the focus (`None`: Enter does nothing); what Escape and the close
/// button give.
struct Answers<C> {
    buttons: Rc<[(C, SharedString, ButtonVariant)]>,
    enter: Option<C>,
    escape: C,
}

/// Open a dialog asking `question` with `answers`. Enter gives the focused button's choice, else
/// `answers.enter`; Escape and the close button give `answers.escape`. Every answer closes the
/// dialog, focuses what had the focus before it opened, then calls `on_choice`.
fn open_choice<C: Copy + PartialEq + 'static>(
    question: Question,
    answers: Answers<C>,
    window: &mut Window,
    cx: &mut App,
    on_choice: impl Fn(C, &mut Window, &mut App) + 'static,
) -> bool {
    if window.has_active_dialog(cx) {
        return false;
    }
    let Answers {
        buttons,
        enter,
        escape,
    } = answers;
    let restore_focus = window.focused(cx);
    let answer = Rc::new(move |choice: C, window: &mut Window, cx: &mut App| {
        if let Some(handle) = &restore_focus {
            window.focus(handle, cx);
        }
        on_choice(choice, window, cx);
    });
    // One focus slot per button, so Enter can tell which button has keyboard focus.
    let slots: Rc<[FocusHandle]> = buttons.iter().map(|_| cx.focus_handle()).collect();

    window.open_dialog(cx, move |dialog, _, cx| {
        let footer = buttons.iter().zip(slots.iter()).enumerate().fold(
            DialogFooter::new(),
            |footer, (ix, (&(choice, ref label, variant), slot))| {
                let answer = answer.clone();
                let button = Button::new(("choice", ix))
                    .label(label.clone())
                    .with_variant(variant)
                    .on_click(move |_, window, cx| {
                        window.close_dialog(cx);
                        answer(choice, window, cx);
                    });
                footer.child(div().track_focus(slot).child(button))
            },
        );
        let (on_enter, on_escape) = (answer.clone(), answer.clone());
        let (buttons, slots) = (buttons.clone(), slots.clone());
        dialog
            .w(px(WIDTH))
            .overlay_closable(false)
            .title(question.title.clone())
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(question.detail.clone()),
            )
            .footer(footer)
            .on_ok(move |_, window, cx| {
                let focused = buttons
                    .iter()
                    .zip(slots.iter())
                    .find(|(_, slot)| slot.contains_focused(window, cx))
                    .map(|(&(choice, ..), _)| choice);
                if let Some(choice) = focused.or(enter) {
                    window.close_dialog(cx);
                    on_enter(choice, window, cx);
                }
                // Closed above, or kept open: never by the Kit behind the answer's back.
                false
            })
            .on_cancel(move |_, window, cx| {
                // Closed here, not by the Kit after this returns: the answer may open the next
                // dialog, which `has_active_dialog` would refuse while this one is still up.
                window.close_dialog(cx);
                on_escape(escape, window, cx);
                false
            })
    });
    true
}
