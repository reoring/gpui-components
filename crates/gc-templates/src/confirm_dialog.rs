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
//! # Look
//!
//! - The title keeps clear of the close button and wraps; the detail is body text and wraps.
//! - A danger button beside a primary one (Don't Save) sits apart on the leading edge, away from
//!   Cancel and the primary button on the trailing edge, so the answer that loses work is never
//!   the neighbour of the one that keeps it. A danger button that is the action itself (Delete)
//!   stays on the trailing edge, and the title then carries `WARNING` in the danger colour: the
//!   button's colour is not the only sign that the answer destroys something.
//! - In a window narrower than `WIDTH` the Kit narrows the dialog, and the buttons wrap onto
//!   another row, still on the trailing edge, instead of being clipped.
//!
//! # Adapt
//!
//! - `SAVE`, `DISCARD`, `CANCEL`, `OK`: the button labels; [`Question`] carries the rest of the
//!   wording, so every call site words its own case.
//! - `WIDTH`: the dialog width; `WARNING`: the sign of a destructive question.
//! - Another set of answers: a `Copy` choice enum and one `open_choice` call listing its buttons,
//!   the answer Enter gives without a focused button (or `None`) and the answer Escape gives.
//!   Keep a danger button out of `enter`: the tests check that the answers here do.
//!
//! # Keys
//!
//! - Enter activates the button that has keyboard focus; without one it is Save in the
//!   unsaved-changes dialog and OK in the notice, and nothing in the destructive confirmation: a
//!   destructive action never runs by default.
//! - Tab moves through the buttons in the order drawn: Don't Save, then Cancel and Save.
//! - Escape and the close button answer Cancel (the notice just closes). A click outside the
//!   dialog does nothing.
//! - The dialog takes the focus when it opens; every way out returns it to what had it before.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::{ActiveTheme as _, Icon, WindowExt as _, h_flex};
use gpui_kit::{
    AnyElement, App, FocusHandle, InteractiveElement as _, IntoElement as _, ParentElement as _,
    Role, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

const WIDTH: f32 = 420.;
const SAVE: &str = "Save";
const DISCARD: &str = "Don't Save";
const CANCEL: &str = "Cancel";
const OK: &str = "OK";
/// The sign before the title of a question whose action destroys something.
const WARNING: IconName = IconName::TriangleAlert;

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
    open_choice(question, unsaved_answers(), window, cx, on_choice)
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
    open_choice(
        question,
        destructive_answers(confirm),
        window,
        cx,
        on_choice,
    )
}

/// Tell the user something with a single OK button (an About box, a finished task). `false` (and
/// no dialog) while another dialog is open.
pub fn show_notice(question: Question, window: &mut Window, cx: &mut App) -> bool {
    open_choice(question, notice_answers(), window, cx, |_, _, _| {})
}

/// The answers of one dialog: `buttons` (choice, label, variant) in footer order; what Enter
/// gives when no button has the focus (`None`: Enter does nothing); what Escape and the close
/// button give.
struct Answers<C> {
    buttons: Rc<[(C, SharedString, ButtonVariant)]>,
    enter: Option<C>,
    escape: C,
}

fn unsaved_answers() -> Answers<UnsavedChoice> {
    let buttons = [
        (
            UnsavedChoice::Discard,
            DISCARD.into(),
            ButtonVariant::Danger,
        ),
        (UnsavedChoice::Cancel, CANCEL.into(), ButtonVariant::Default),
        (UnsavedChoice::Save, SAVE.into(), ButtonVariant::Primary),
    ];
    Answers {
        buttons: buttons.into(),
        enter: Some(UnsavedChoice::Save),
        escape: UnsavedChoice::Cancel,
    }
}

fn destructive_answers(confirm: SharedString) -> Answers<ConfirmChoice> {
    let buttons = [
        (ConfirmChoice::Cancel, CANCEL.into(), ButtonVariant::Default),
        (ConfirmChoice::Confirm, confirm, ButtonVariant::Danger),
    ];
    Answers {
        buttons: buttons.into(),
        enter: None,
        escape: ConfirmChoice::Cancel,
    }
}

fn notice_answers() -> Answers<()> {
    Answers {
        buttons: [((), OK.into(), ButtonVariant::Primary)].into(),
        enter: Some(()),
        escape: (),
    }
}

/// Whether a button of `variant` among `variants` sits apart on the leading edge: a danger button
/// beside a primary one is an alternative to the expected answer, not the action itself.
fn leads(variant: ButtonVariant, variants: &[ButtonVariant]) -> bool {
    variant == ButtonVariant::Danger && variants.contains(&ButtonVariant::Primary)
}

/// Whether the question's action destroys something: a danger button and no primary one.
fn destroys(variants: &[ButtonVariant]) -> bool {
    variants.contains(&ButtonVariant::Danger) && !variants.contains(&ButtonVariant::Primary)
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
    let variants: Vec<ButtonVariant> = buttons.iter().map(|&(_, _, variant)| variant).collect();
    let warns = destroys(&variants);

    window.open_dialog(cx, move |dialog, _, cx| {
        let theme = cx.theme();
        let (mut lead, mut trail): (Vec<AnyElement>, Vec<AnyElement>) = (Vec::new(), Vec::new());
        for (ix, (&(choice, ref label, variant), slot)) in
            buttons.iter().zip(slots.iter()).enumerate()
        {
            let answer = answer.clone();
            let button = Button::new(("choice", ix))
                .label(label.clone())
                .with_variant(variant)
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    answer(choice, window, cx);
                });
            let button = div().track_focus(slot).child(button).into_any_element();
            if leads(variant, &variants) {
                lead.push(button);
            } else {
                trail.push(button);
            }
        }
        let footer = DialogFooter::new()
            .justify_between()
            .items_start()
            .child(h_flex().flex_none().gap_2().children(lead))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .flex_wrap()
                    .justify_end()
                    .gap_2()
                    .children(trail),
            );
        let title = h_flex()
            .items_start()
            .gap_2()
            // Clear of the Kit's close button, which sits over the title's trailing end.
            .pr_4()
            .children(warns.then(|| {
                Icon::new(WARNING)
                    .size_4()
                    .flex_none()
                    .mt_0p5()
                    .text_color(theme.danger)
            }))
            .child(div().flex_1().min_w_0().child(question.title.clone()));
        let detail = div()
            .id("confirm-detail")
            .role(Role::Label)
            .aria_label(question.detail.clone())
            .text_sm()
            .text_color(theme.foreground)
            .child(question.detail.clone());
        let (on_enter, on_escape) = (answer.clone(), answer.clone());
        let (buttons, slots) = (buttons.clone(), slots.clone());
        dialog
            .w(px(WIDTH))
            .overlay_closable(false)
            .title(title)
            .child(detail)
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

#[cfg(test)]
mod tests {
    // Not `super::*`: the glob would bring in GPUI's `test` attribute in place of the built-in one.
    use super::{
        Answers, ConfirmChoice, UnsavedChoice, destroys, destructive_answers, leads,
        notice_answers, unsaved_answers,
    };
    use gpui_kit::component::button::ButtonVariant;

    /// The variants of the buttons of `answers`, in footer order, and the one Enter gives without
    /// a focused button.
    fn variants<C: Copy + PartialEq>(
        answers: &Answers<C>,
    ) -> (Vec<ButtonVariant>, Option<ButtonVariant>) {
        let variants = answers
            .buttons
            .iter()
            .map(|&(_, _, variant)| variant)
            .collect();
        let enter = answers.enter.and_then(|enter| {
            (answers.buttons.iter())
                .find(|&&(choice, ..)| choice == enter)
                .map(|&(_, _, variant)| variant)
        });
        (variants, enter)
    }

    #[test]
    fn enter_without_a_focused_button_never_answers_with_a_danger_button() {
        assert_eq!(variants(&unsaved_answers()).1, Some(ButtonVariant::Primary));
        assert_eq!(variants(&destructive_answers("Delete".into())).1, None);
        assert_eq!(variants(&notice_answers()).1, Some(ButtonVariant::Primary));
    }

    #[test]
    fn escape_never_goes_ahead() {
        assert_eq!(unsaved_answers().escape, UnsavedChoice::Cancel);
        assert_eq!(
            destructive_answers("Delete".into()).escape,
            ConfirmChoice::Cancel
        );
    }

    #[test]
    fn a_danger_alternative_leads_and_a_danger_action_trails_under_a_warning() {
        let (unsaved, _) = variants(&unsaved_answers());
        let placed: Vec<bool> = unsaved.iter().map(|&v| leads(v, &unsaved)).collect();
        assert_eq!(placed, [true, false, false]);
        assert!(!destroys(&unsaved));

        let (delete, _) = variants(&destructive_answers("Delete".into()));
        assert!(delete.iter().all(|&v| !leads(v, &delete)));
        assert!(destroys(&delete));
        assert!(!destroys(&variants(&notice_answers()).0));
    }
}
