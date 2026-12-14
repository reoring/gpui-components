//! Review dialog: a Kit dialog that shows what a change would do before it is made and asks for
//! confirmation — a title, the values the person gives (inputs), the change as lines of a path
//! with its value before and after (or a state in their place: being read, unavailable), why it
//! cannot be confirmed, a note, and Cancel beside one confirming button, primary or destructive.
//! It reports each edit of an input and, at the end, a plain choice.
//!
//! [`open_review_dialog`] opens the dialog from a [`Review`] and returns an [`OpenReview`]. The
//! dialog holds the review in an entity and draws from it on every frame, as `form-dialog` draws
//! from its draft. When the application learns more (the lines were read, a reason appeared, an
//! input was edited) it hands the open dialog a whole new `Review` with [`OpenReview::show`],
//! which replaces the one drawn and asks for a frame: the dialog is not reopened and the focus
//! stays where it is. Every edit of an input is reported as [`ReviewEvent::Edit`] (which input,
//! its new text) and the dialog stays open. Every answer closes the dialog, gives the focus back
//! to what had it before the dialog opened, and only then reports [`ReviewEvent::Answer`]. What
//! confirming does stays with the caller. Dialogs do not stack: while another dialog is open
//! nothing opens and the function returns `None`.
//!
//! # Use
//!
//! ```ignore
//! let review = Review {
//!     title: "Change Deployment web in shop".into(),
//!     action: "Scale".into(),
//!     inputs: vec![ReviewInput {
//!         id: "replicas".into(),
//!         title: "Replicas".into(),
//!         kind: InputKind::Number { min: 0, max: 10_000 },
//!         text: "3".into(),
//!         problem: None,
//!     }],
//!     change: Change::Reading,
//!     blocked: None,
//!     note: "".into(),
//!     confirm: "Scale".into(),
//!     destructive: false,
//! };
//! let view = cx.entity().downgrade();
//! self.open = open_review_dialog(review.clone(), window, cx, move |event, _, cx| {
//!     view.update(cx, |this, cx| match event {
//!         ReviewEvent::Answer(ReviewChoice::Confirm) => this.send(cx),
//!         ReviewEvent::Answer(ReviewChoice::Cancel) => this.drop_proposal(cx),
//!         // Validate, ask for a new dry run, then `show` the review that follows.
//!         ReviewEvent::Edit { input, text } => this.set_input(input, text, cx),
//!     })
//!     .ok();
//! });
//! // Later, when the dry run answers:
//! if let Some(open) = &self.open {
//!     open.show(Review { change: Change::Lines(lines), ..review }, cx);
//! }
//! ```
//!
//! Open it from an event handler or a `window.defer` callback, not while the window is being
//! built: the Kit's `Root` must already wrap the window's view (`gpui_kit::open_window` sets it
//! up). Focus what the answer should return to before calling. `show` after the dialog has closed
//! draws nothing; drop the handle when the answer arrives.
//!
//! # Inputs
//!
//! - [`Review::inputs`] sit between the title lines and the change, in order: each a label, its
//!   control, and under it [`ReviewInput::problem`] in the danger colour. A problem disables the
//!   confirming button, as [`Review::blocked`] does; the application words it.
//! - [`InputKind::Number`] is the Kit's number input (`NUMBER_WIDTH` wide): typing, its stepper,
//!   Up and Down. Its bounds go to the Kit's input, which has no place to draw them: the stepper
//!   and the keys stay within them, and leaving the field brings a number outside them to the
//!   nearer bound (reported as an edit). The problem is where a person reads them.
//!   [`InputKind::Text`] is a text field across the dialog. [`InputKind::Choice`] is a segmented
//!   control up to `SEGMENTS` options, a select (`CHOICE_WIDTH` wide) with more.
//! - **The open dialog owns its controls.** A control is made from [`ReviewInput::text`] when its
//!   input first appears, and kept while a shown review has an input with its id and kind. `show`
//!   never writes a kept control: what was typed, the caret and the focus stay, whatever text the
//!   new review carries (an echo of the edit, or an older one that arrived late). An input whose
//!   kind changed (other bounds or options) gets a new control from its text; one that is gone
//!   loses its control.
//! - Every change of a control is an edit: each keystroke, a step, a choice. A click on the
//!   chosen segment changes nothing. After an answer nothing more is reported.
//! - Answer an edit with `show` from the callback itself: the review that follows the new text,
//!   or one in `Change::Reading` (or with a problem) while the application works it out. Until
//!   then the dialog confirms the review it has. [`ReviewEvent::Answer`] carries no values: the
//!   application has them from the edits.
//!
//! # Look
//!
//! - The title, and under it in the muted body size what was pressed ([`Review::action`]).
//! - A line is a sign, the path and the values, all in the theme's mono font: `~ spec.replicas
//!   3 → 5` (the value before muted), `+ metadata.labels.tier web` (the sign in the success
//!   colour) and `− spec.paused true` (the sign in the danger colour, the value struck through).
//!   A line whose path or values do not fit their column (`stacked`) puts the path on its own row
//!   and each value on a row under it; a value longer than `CLAMP_CHARS` characters or
//!   `CLAMP_LINES` lines is cut to `CLAMP_LINES` lines and shows the whole value in a tooltip.
//! - The columns follow the dialog's width. In a window narrower than `WIDTH` the Kit narrows
//!   the dialog, and fewer characters fit beside the path (`value_chars`); once values would have
//!   less than `VALUE_MIN` rems there, every line stacks. A larger rem (UI scale) does the same.
//! - Lines under `SENT` have a caption, and so do more than `SUMMARY_FROM` lines of a change
//!   (`CHANGES`). Past `SUMMARY_FROM` lines the caption counts those that change, add and remove
//!   a member, by sign and colour in figures of equal width, so a long change reads at a glance;
//!   it is read as `Changes, 200 lines: 160 changed, 20 added, 20 removed` (`counted`).
//! - The inputs and the lines sit in the Kit dialog's body, which scrolls inside the dialog once
//!   the dialog reaches the window's height; the title, the note, the reason and the buttons stay
//!   in view. Every line is drawn: meant for up to a few hundred lines.
//! - [`Change::Reading`] shows a spinner and `READING` in place of the lines and disables the
//!   confirming button: nothing is confirmed unseen. [`Change::Unavailable`] shows its reason,
//!   then the lines under `SENT` when it has any; it can be confirmed.
//! - `Change::Lines` without lines (a delete) and without inputs has no body and is
//!   `COMPACT_WIDTH` wide: the dialog is as compact as the `confirm-dialog` destructive
//!   confirmation.
//! - The note, then [`Review::blocked`] in the danger colour, sit above the buttons. A reason
//!   disables the confirming button. Without one, inputs with a problem are named there too
//!   (`FIX`, `held`): their problems sit above the lines, which may have scrolled them away, and
//!   a disabled button is never left unexplained.
//! - The title keeps clear of the close button; the buttons wrap onto another row, still on the
//!   trailing edge, when the dialog is too narrow for them.
//! - Read by assistive technology: the title is a heading, each control is named by its input's
//!   title (a segmented control is a group of that name, its segments toggle buttons), an input's
//!   problem is an alert, the caption a label, the lines a list whose items read `spec.replicas
//!   from 3 to 5` (`spoken`), the state a status, the reason an alert, the inputs to correct a
//!   status.
//!
//! # Adapt
//!
//! - `CANCEL`, `READING`, `SENT`, `CHANGES`, `FIX`, and the words a line and the caption are read
//!   with (`FROM`, `TO`, `CHANGED`, `ADDED`, `REMOVED`, `LINES`); [`Review`] carries the rest of
//!   the wording.
//! - `WIDTH` (`COMPACT_WIDTH` without a body), `PATH_WIDTH` and the characters that fit beside
//!   it at `REM` (`PATH_CHARS`, `VALUE_CHARS`): change them together; `DIALOG_PADDING` and
//!   `LINE_CHROME` follow the Kit's dialog and `line_row`. `VALUE_MIN`, `SUMMARY_FROM`.
//!   `NUMBER_WIDTH`, `CHOICE_WIDTH`, and `SEGMENTS`, the most options drawn as segments.
//! - The signs and their colours in `line_sign`.
//!
//! # Keys
//!
//! - Tab moves through the inputs, then Cancel and the confirming button.
//! - Enter confirms when the confirming button is primary and enabled, with the focus on the
//!   dialog or in a number or text field. For a destructive one Enter does nothing unless a
//!   button has the focus: a destructive change never runs by default. With a button focused
//!   Enter activates it (the close button cancels); on a disabled confirming button it does
//!   nothing. On a segment or a select Enter is the control's own.
//! - Escape and the close button cancel. A click outside the dialog does nothing.
//! - The first number or text field takes the focus when the dialog opens; without one, the
//!   dialog does. A new review keeps the focus where it is (a confirming button that becomes
//!   disabled keeps it too, a field keeps its caret and its text); every way out returns it to
//!   what had it before.

use std::cell::{Cell, OnceCell};
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::button::{
    Button, ButtonVariants as _, Toggle, ToggleGroup, ToggleVariants as _,
};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{Input, InputEvent, InputState, NumberInput};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IndexPath, Sizable as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Div, Entity, FocusHandle, FontFeatures, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px, rems,
};

const WIDTH: f32 = 600.;
/// Width of a dialog without lines, inputs or a state: `confirm-dialog`'s.
const COMPACT_WIDTH: f32 = 420.;
/// Width of the path column of a line that fits on one row, in rems; `PATH_CHARS` characters of
/// the mono font fit in it, and `VALUE_CHARS` beside it in a dialog `WIDTH` wide at `REM`.
const PATH_WIDTH: f32 = 15.;
const PATH_CHARS: usize = 28;
const VALUE_CHARS: usize = 28;
/// The rem, in px, the character counts were measured at.
const REM: f32 = 16.;
/// The Kit dialog's padding on both sides together, in px.
const DIALOG_PADDING: f32 = 32.;
/// What a one-row line spends on other than its path and values, in rems: the frame's padding
/// (`px_3` a side), the sign, and the gaps after the sign and after the path (`gap_2` each).
const LINE_CHROME: f32 = 1.5 + SIGN_WIDTH + 1.;
/// The least room, in rems, values keep beside the path; with less, every line stacks.
const VALUE_MIN: f32 = 6.;
/// Width of a line's sign, in rems.
const SIGN_WIDTH: f32 = 1.;
/// Characters the arrow between two values counts as.
const ARROW_CHARS: usize = 3;
/// A value longer than this many characters, or than `CLAMP_LINES` lines, is cut.
const CLAMP_CHARS: usize = 180;
const CLAMP_LINES: usize = 3;
/// More lines than this get a caption that counts them.
const SUMMARY_FROM: usize = 3;
/// Widest a long value's tooltip grows before it wraps, in rems.
const TOOLTIP_WIDTH: f32 = 30.;
/// Width of a number input and of a select, in rems.
const NUMBER_WIDTH: f32 = 10.;
const CHOICE_WIDTH: f32 = 15.;
/// A choice of up to this many options is a segmented control, of more a select.
const SEGMENTS: usize = 4;
const CANCEL: &str = "Cancel";
const READING: &str = "Reading what the change would do…";
const SENT: &str = "What will be sent";
const CHANGES: &str = "Changes";
/// Opens the sentence naming the inputs to correct before confirming.
const FIX: &str = "Correct before confirming:";
const FROM: &str = "from";
const TO: &str = "to";
const CHANGED: &str = "changed";
const ADDED: &str = "added";
const REMOVED: &str = "removed";
const LINES: &str = "lines";

/// What the dialog shows; [`OpenReview::show`] replaces it while the dialog is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Review {
    /// What is changed, e.g. "Change Deployment web in shop".
    pub title: SharedString,
    /// What was pressed, e.g. "Restart", in a quieter line under the title; empty for none.
    pub action: SharedString,
    /// The values the person gives before confirming, in order; none for a change without.
    pub inputs: Vec<ReviewInput>,
    pub change: Change,
    /// Why it cannot be confirmed, one sentence; disables the confirming button.
    pub blocked: Option<SharedString>,
    /// A sentence under the lines, e.g. "Waits 5 seconds and can be cancelled."; empty for none.
    pub note: SharedString,
    /// The confirming button's label: the verb.
    pub confirm: SharedString,
    /// Draw the confirming button as destructive; Enter then confirms only from that button.
    pub destructive: bool,
}

/// A value the person gives in the review, e.g. the number of replicas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewInput {
    /// The application's name for it, unique among the review's inputs; an edit names it.
    pub id: SharedString,
    /// Its label, e.g. "Replicas": drawn over the control, and the control's accessible name.
    pub title: SharedString,
    pub kind: InputKind,
    /// The value its control starts with. A kept control is never written: see `# Inputs`.
    pub text: SharedString,
    /// What is wrong with the value, one sentence, under the control in the danger colour; it
    /// disables the confirming button.
    pub problem: Option<SharedString>,
}

/// What an input takes, and so its control.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputKind {
    /// A whole number from `min` to `max`, both included: a number input.
    Number { min: i64, max: i64 },
    /// Any text: a text field.
    Text,
    /// One of `options`, reported by its text: a segmented control or a select.
    Choice { options: Vec<SharedString> },
}

/// What the change does, or why that cannot be shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// The lines are being fetched; confirming waits for them.
    Reading,
    /// The lines; none for a change that has nothing to show, such as a delete.
    Lines(Vec<Line>),
    /// What the change does could not be read: `reason`, one sentence, and optionally what will
    /// be sent, as lines.
    Unavailable {
        reason: SharedString,
        sent: Vec<Line>,
    },
}

/// One member the change touches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// Where the member is, e.g. `spec.replicas`.
    pub path: SharedString,
    /// Its value now; `None` when the change adds it.
    pub before: Option<SharedString>,
    /// Its value after the change; `None` when the change removes it.
    pub after: Option<SharedString>,
}

/// The answer of [`open_review_dialog`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewChoice {
    Confirm,
    /// Cancel, Escape or the close button.
    Cancel,
}

/// What [`open_review_dialog`] reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReviewEvent {
    /// The dialog closed with this answer, and the focus is back where it was before.
    Answer(ReviewChoice),
    /// The person changed input `input` ([`ReviewInput::id`]) to `text`. The dialog stays open;
    /// answer with [`OpenReview::show`].
    Edit {
        input: SharedString,
        text: SharedString,
    },
}

/// The open dialog, to give it what is known now.
#[derive(Clone)]
pub struct OpenReview {
    shown: Entity<Shown>,
}

impl OpenReview {
    /// Draw `review` in the open dialog from the next frame on. Its inputs' controls are kept
    /// (see `# Inputs`).
    pub fn show(&self, review: Review, cx: &mut App) {
        self.shown.update(cx, |shown, cx| {
            shown.review = review;
            cx.notify();
        });
    }
}

/// What a line does to its member, with the values it shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edit<'a> {
    Changed(&'a str, &'a str),
    Added(&'a str),
    /// The value it had, when known. A line without either value removes its member.
    Removed(Option<&'a str>),
}

fn edit(line: &Line) -> Edit<'_> {
    match (line.before.as_deref(), line.after.as_deref()) {
        (Some(before), Some(after)) => Edit::Changed(before, after),
        (None, Some(after)) => Edit::Added(after),
        (before, None) => Edit::Removed(before),
    }
}

/// How assistive technology reads a line: `spec.replicas from 3 to 5`,
/// `metadata.labels.tier added web`, `spec.paused removed true`.
fn spoken(line: &Line) -> String {
    let path = &line.path;
    match edit(line) {
        Edit::Changed(before, after) => format!("{path} {FROM} {before} {TO} {after}"),
        Edit::Added(after) => format!("{path} {ADDED} {after}"),
        Edit::Removed(Some(before)) => format!("{path} {REMOVED} {before}"),
        Edit::Removed(None) => format!("{path} {REMOVED}"),
    }
}

/// The width the Kit gives a dialog asking for `width` px in a viewport `viewport` px wide: never
/// wider than the viewport less `margin` on each side.
fn shown_width(width: f32, viewport: f32, margin: f32) -> f32 {
    width.min(viewport - 2. * margin).max(0.)
}

/// How many characters of values fit beside the path in a dialog `width` px wide at a rem of
/// `rem` px: `VALUE_CHARS` at `WIDTH` and `REM`, in proportion to the room otherwise; `None` when
/// values would have less than `VALUE_MIN` rems, and every line stacks.
fn value_chars(width: f32, rem: f32) -> Option<usize> {
    let room = |width: f32, rem: f32| (width - DIALOG_PADDING) / rem - LINE_CHROME - PATH_WIDTH;
    let here = room(width, rem);
    (here >= VALUE_MIN).then(|| (VALUE_CHARS as f32 * (here / room(WIDTH, REM))).floor() as usize)
}

/// Whether a line needs more than one row: its path does not fit its column, its values do not
/// fit in `room` characters (`None`: no room beside the path at all), or a value has more than
/// one line.
fn stacked(line: &Line, room: Option<usize>) -> bool {
    let Some(room) = room else {
        return true;
    };
    let chars = |text: &str| text.chars().count();
    let (values, multiline) = match edit(line) {
        Edit::Changed(before, after) => (
            chars(before) + ARROW_CHARS + chars(after),
            before.contains('\n') || after.contains('\n'),
        ),
        Edit::Added(value) | Edit::Removed(Some(value)) => (chars(value), value.contains('\n')),
        Edit::Removed(None) => (0, false),
    };
    chars(&line.path) > PATH_CHARS || values > room || multiline
}

/// How many of `lines` change, add and remove a member.
fn tally(lines: &[Line]) -> (usize, usize, usize) {
    let (mut changed, mut added, mut removed) = (0, 0, 0);
    for line in lines {
        match edit(line) {
            Edit::Changed(..) => changed += 1,
            Edit::Added(_) => added += 1,
            Edit::Removed(_) => removed += 1,
        }
    }
    (changed, added, removed)
}

/// How assistive technology reads the count of `lines`: `200 lines: 160 changed, 20 added,
/// 20 removed`, leaving out a kind without lines.
fn counted(lines: &[Line]) -> String {
    let (changed, added, removed) = tally(lines);
    let kinds = [(changed, CHANGED), (added, ADDED), (removed, REMOVED)]
        .into_iter()
        .filter(|&(count, _)| count > 0)
        .map(|(count, word)| format!("{count} {word}"))
        .collect::<Vec<_>>()
        .join(", ");
    format!("{} {LINES}: {kinds}", lines.len())
}

/// The sentence that names the inputs to correct before confirming; `None` without an input
/// with a problem, or when the reason it is blocked already says why it cannot be confirmed.
fn held(review: &Review) -> Option<String> {
    if review.blocked.is_some() {
        return None;
    }
    let titles = (review.inputs.iter())
        .filter(|input| input.problem.is_some())
        .map(|input| input.title.as_ref())
        .collect::<Vec<&str>>();
    (!titles.is_empty()).then(|| format!("{FIX} {}.", titles.join(", ")))
}

/// Digits of equal width (OpenType `tnum`), so counts line up.
fn tabular_figures() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// Whether a value is cut to `CLAMP_LINES` lines, with the whole of it in a tooltip.
fn clamped(value: &str) -> bool {
    value.chars().count() > CLAMP_CHARS || value.lines().count() > CLAMP_LINES
}

/// Whether the confirming button is enabled: nothing blocks the change, it is not being read, and
/// no input has a problem.
fn confirmable(review: &Review) -> bool {
    review.blocked.is_none()
        && review.change != Change::Reading
        && review.inputs.iter().all(|input| input.problem.is_none())
}

/// What has keyboard focus when Enter is pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Focused {
    /// The dialog itself, or nothing.
    Nothing,
    /// A number or a text field, which leaves Enter to the dialog.
    Field,
    /// A segment or a select, whose Enter is its own.
    Choice,
    Cancel,
    Confirm,
    /// The Kit's close button: the only other control of the dialog.
    Close,
}

/// What Enter answers: the focused button's choice, or confirming when nothing or a field is
/// focused and the change is neither destructive nor disabled; `None` does nothing.
fn enter(review: &Review, focused: Focused) -> Option<ReviewChoice> {
    match focused {
        Focused::Cancel | Focused::Close => Some(ReviewChoice::Cancel),
        Focused::Confirm => confirmable(review).then_some(ReviewChoice::Confirm),
        Focused::Choice => None,
        Focused::Nothing | Focused::Field => {
            (confirmable(review) && !review.destructive).then_some(ReviewChoice::Confirm)
        }
    }
}

/// For each of `inputs`, the control of `controls` (each an input's id and kind) it keeps: one
/// with its id and kind, whatever text the input carries now; `None` when it needs a new one.
fn reuse(controls: &[(&str, &InputKind)], inputs: &[ReviewInput]) -> Vec<Option<usize>> {
    inputs
        .iter()
        .map(|input| {
            controls
                .iter()
                .position(|&(id, kind)| id == input.id.as_ref() && *kind == input.kind)
        })
        .collect()
}

/// Whether a choice among `options` is a segmented control rather than a select.
fn segmented(options: &[SharedString]) -> bool {
    options.len() <= SEGMENTS
}

/// The option a click on a segmented control chose, from the segments' states after it; `None`
/// when the click cleared the chosen one, which changes nothing.
fn picked(checks: &[bool], options: &[SharedString]) -> Option<SharedString> {
    let ix = checks.iter().position(|&checked| checked)?;
    options.get(ix).cloned()
}

/// The input whose control takes the focus when the dialog opens: the first that takes typing.
fn starts_focused(inputs: &[ReviewInput]) -> Option<usize> {
    inputs
        .iter()
        .position(|input| !matches!(input.kind, InputKind::Choice { .. }))
}

/// Open a dialog reviewing `review`. Every edit of an input calls `on_event` with
/// [`ReviewEvent::Edit`]; every answer closes the dialog, focuses what had the focus before it
/// opened, then calls `on_event` with [`ReviewEvent::Answer`]. `None` (and no dialog) while
/// another dialog is open.
pub fn open_review_dialog(
    review: Review,
    window: &mut Window,
    cx: &mut App,
    on_event: impl Fn(ReviewEvent, &mut Window, &mut App) + 'static,
) -> Option<OpenReview> {
    if window.has_active_dialog(cx) {
        return None;
    }
    let restore_focus = window.focused(cx);
    let on_event = Rc::new(on_event);
    // Set by the answer: what a control does as the dialog closes (a number brought within its
    // bounds as it loses the focus) is no longer an edit.
    let answered = Rc::new(Cell::new(false));
    let report: Report = {
        let (on_event, answered) = (on_event.clone(), answered.clone());
        Rc::new(move |event, window: &mut Window, cx: &mut App| {
            if !answered.get() {
                on_event(event, window, cx);
            }
        })
    };
    let answer: Answer = Rc::new(move |choice, window: &mut Window, cx: &mut App| {
        answered.set(true);
        // Closed here, not by the Kit afterwards: the answer may open the next dialog.
        window.close_dialog(cx);
        if let Some(handle) = &restore_focus {
            window.focus(handle, cx);
        }
        on_event(ReviewEvent::Answer(choice), window, cx);
    });
    let shown = cx.new(|cx| {
        let mut shown = Shown {
            review,
            controls: Vec::new(),
        };
        shown.sync(&report, window, cx);
        shown
    });
    // Focus slots of the footer buttons, and the dialog's own focus, so Enter can tell which
    // control has keyboard focus.
    let slots = Slots {
        cancel: cx.focus_handle(),
        confirm: cx.focus_handle(),
        dialog: Rc::default(),
    };
    let dialog_focus = slots.dialog.clone();

    let state = shown.clone();
    window.open_dialog(cx, move |dialog, window, cx| {
        state.update(cx, |shown, cx| shown.sync(&report, window, cx));
        let shown = state.read(cx);
        let review = &shown.review;
        let (on_enter, on_escape) = (answer.clone(), answer.clone());
        let (at_enter, enter_slots) = (state.clone(), slots.clone());
        // A body unless the change has no lines (a delete); without one or inputs, compact.
        let has_body = !matches!(&review.change, Change::Lines(lines) if lines.is_empty());
        let width = if has_body || !review.inputs.is_empty() {
            WIDTH
        } else {
            COMPACT_WIDTH
        };
        let viewport = f32::from(window.viewport_size().width);
        let margin = f32::from(cx.theme().spacing_tokens().lg);
        let room = value_chars(
            shown_width(width, viewport, margin),
            f32::from(window.rem_size()),
        );
        let body = body(&review.change, room, cx);
        // Space between the inputs and the change under them.
        let inputs = input_list(shown, &state, &report, cx)
            .map(|inputs| inputs.when(body.is_some(), |inputs| inputs.pb_4()));
        dialog
            .w(px(width))
            .overlay_closable(false)
            .title(heading(review, cx))
            .children(inputs)
            .children(body)
            .footer(footer(review, &slots, answer.clone(), &state, cx))
            .on_ok(move |_, window, cx| {
                let shown = at_enter.read(cx);
                let focused = enter_slots.focused(&shown.controls, window, cx);
                if let Some(choice) = enter(&shown.review, focused) {
                    on_enter(choice, window, cx);
                }
                // Answered above, or kept open: never closed by the Kit behind the answer's back.
                false
            })
            .on_cancel(move |_, window, cx| {
                on_escape(ReviewChoice::Cancel, window, cx);
                false
            })
    });
    // The Kit focuses the dialog itself as it opens.
    if let Some(handle) = window.focused(cx) {
        dialog_focus.set(handle).ok();
    }
    let first = starts_focused(&shown.read(cx).review.inputs).and_then(|ix| {
        match &shown.read(cx).controls.get(ix)?.state {
            State::Field(input) => Some(input.clone()),
            State::Select(..) | State::Segments(_) => None,
        }
    });
    if let Some(input) = first {
        input.update(cx, |input, cx| input.focus(window, cx));
    }
    Some(OpenReview { shown })
}

type Answer = Rc<dyn Fn(ReviewChoice, &mut Window, &mut App)>;
/// Reports an edit unless the dialog has answered.
type Report = Rc<dyn Fn(ReviewEvent, &mut Window, &mut App)>;

/// What the open dialog draws: the review, and a control for each of its inputs.
struct Shown {
    review: Review,
    /// In the order of `review.inputs`.
    controls: Vec<Control>,
}

/// The control of one input, kept while the review has an input with its id and kind.
struct Control {
    id: SharedString,
    kind: InputKind,
    /// Tracks the focus around the control, so Enter can tell that it is in it.
    slot: FocusHandle,
    state: State,
    /// Reports the changes of a field or a select.
    _changes: Option<Subscription>,
}

/// What a control holds: what the person typed or chose.
enum State {
    /// A number or a text: the Kit's input.
    Field(Entity<InputState>),
    Select(Entity<SelectState<Vec<SharedString>>>),
    /// The option chosen in a segmented control.
    Segments(SharedString),
}

impl Shown {
    /// Gives every input of the review its control: the one it had ([`reuse`]), else a new one.
    fn sync(&mut self, report: &Report, window: &mut Window, cx: &mut App) {
        let had: Vec<(&str, &InputKind)> = (self.controls.iter())
            .map(|control| (control.id.as_ref(), &control.kind))
            .collect();
        let plan = reuse(&had, &self.review.inputs);
        let unchanged = plan.len() == self.controls.len()
            && plan.iter().enumerate().all(|(ix, &kept)| kept == Some(ix));
        if unchanged {
            return;
        }
        let mut old: Vec<Option<Control>> = self.controls.drain(..).map(Some).collect();
        self.controls = (self.review.inputs.iter().zip(plan))
            .map(|(input, kept)| {
                kept.and_then(|ix| old.get_mut(ix)?.take())
                    .unwrap_or_else(|| control(input, report, window, cx))
            })
            .collect();
    }

    /// Records the option chosen in the segmented control of input `id`.
    fn choose(&mut self, id: &str, option: SharedString) {
        for control in &mut self.controls {
            if control.id.as_ref() == id
                && let State::Segments(chosen) = &mut control.state
            {
                *chosen = option.clone();
            }
        }
    }
}

/// A new control for `input`, holding its text; its changes are reported through `report`.
fn control(input: &ReviewInput, report: &Report, window: &mut Window, cx: &mut App) -> Control {
    let id = input.id.clone();
    let (state, changes) = match &input.kind {
        InputKind::Choice { options } if segmented(options) => {
            (State::Segments(input.text.clone()), None)
        }
        InputKind::Choice { options } => {
            let selected = (options.iter())
                .position(|option| *option == input.text)
                .map(IndexPath::new);
            let select = cx.new(|cx| SelectState::new(options.clone(), selected, window, cx));
            let (id, report) = (id.clone(), report.clone());
            let changes = window.subscribe(&select, cx, move |_, event, window, cx| {
                let SelectEvent::Confirm(Some(text)) = event else {
                    return;
                };
                let (input, text) = (id.clone(), text.clone());
                report(ReviewEvent::Edit { input, text }, window, cx);
            });
            (State::Select(select), Some(changes))
        }
        kind => {
            let field = cx.new(|cx| {
                let field = InputState::new(window, cx).default_value(input.text.clone());
                match kind {
                    // The number input names its text by the placeholder.
                    &InputKind::Number { min, max } => (field.placeholder(input.title.clone()))
                        .min(min as f64)
                        .max(max as f64),
                    InputKind::Text | InputKind::Choice { .. } => field,
                }
            });
            let (id, report) = (id.clone(), report.clone());
            let changes = window.subscribe(&field, cx, move |field, event, window, cx| {
                if let InputEvent::Change = event {
                    let (input, text) = (id.clone(), field.read(cx).value());
                    report(ReviewEvent::Edit { input, text }, window, cx);
                }
            });
            (State::Field(field), Some(changes))
        }
    };
    Control {
        id,
        kind: input.kind.clone(),
        slot: cx.focus_handle(),
        state,
        _changes: changes,
    }
}

/// The focus slots around the two footer buttons, and what the dialog focuses as it opens.
#[derive(Clone)]
struct Slots {
    cancel: FocusHandle,
    confirm: FocusHandle,
    dialog: Rc<OnceCell<FocusHandle>>,
}

impl Slots {
    fn focused(&self, controls: &[Control], window: &Window, cx: &App) -> Focused {
        let control = controls
            .iter()
            .find(|control| control.slot.contains_focused(window, cx));
        if self.cancel.contains_focused(window, cx) {
            Focused::Cancel
        } else if self.confirm.contains_focused(window, cx) {
            Focused::Confirm
        } else if let Some(control) = control {
            match control.kind {
                InputKind::Choice { .. } => Focused::Choice,
                InputKind::Number { .. } | InputKind::Text => Focused::Field,
            }
        } else if window
            .focused(cx)
            .is_some_and(|focused| self.dialog.get() != Some(&focused))
        {
            Focused::Close
        } else {
            Focused::Nothing
        }
    }
}

/// The title, and what was pressed under it.
fn heading(review: &Review, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    v_flex()
        .gap_1()
        // Clear of the Kit's close button, which sits over the title's trailing end.
        .pr_4()
        .child(
            div()
                .id("review-title")
                .role(Role::Heading)
                .aria_level(2)
                .aria_label(review.title.clone())
                .child(review.title.clone()),
        )
        .when(!review.action.is_empty(), |heading| {
            heading.child(
                sentence("review-action", Role::Label, &review.action, muted)
                    .font_weight(FontWeight::NORMAL),
            )
        })
}

/// One sentence in the body size and `color`, read as `role`.
fn sentence(id: &'static str, role: Role, text: &SharedString, color: Hsla) -> Stateful<Div> {
    div()
        .id(id)
        .role(role)
        .aria_label(text.clone())
        .text_sm()
        .text_color(color)
        .child(text.clone())
}

/// The state and the lines, with values given `room` characters beside the path (see
/// [`stacked`]); `None` when there is nothing to show.
fn body(change: &Change, room: Option<usize>, cx: &App) -> Option<Div> {
    let muted = cx.theme().muted_foreground;
    // A sentence that wraps, after the spinner while reading.
    let status = |text: SharedString, reading: bool| {
        h_flex()
            .id("review-state")
            .role(Role::Status)
            .aria_label(text.clone())
            .gap_2()
            .text_sm()
            .text_color(muted)
            .when(reading, |status| {
                status.child(div().flex_none().child(Spinner::new().small()))
            })
            .child(div().flex_1().min_w_0().whitespace_normal().child(text))
    };
    match change {
        Change::Reading => Some(div().child(status(READING.into(), true))),
        Change::Lines(lines) if lines.is_empty() => None,
        Change::Lines(lines) => Some(
            v_flex()
                .gap_1()
                .when(lines.len() > SUMMARY_FROM, |body| {
                    body.child(caption(CHANGES, lines, cx))
                })
                .child(line_list(lines, CHANGES, room, cx)),
        ),
        Change::Unavailable { reason, sent } => {
            Some(v_flex().gap_3().child(status(reason.clone(), false)).when(
                !sent.is_empty(),
                |body| {
                    body.child(
                        v_flex()
                            .gap_1()
                            .child(caption(SENT, sent, cx))
                            .child(line_list(sent, SENT, room, cx)),
                    )
                },
            ))
        }
    }
}

/// The caption over `lines`: `label`, and past `SUMMARY_FROM` lines how many change, add and
/// remove a member, each count after its line's sign; read as `label` then [`counted`].
fn caption(label: &'static str, lines: &[Line], cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let long = lines.len() > SUMMARY_FROM;
    let (changed, added, removed) = tally(lines);
    let kinds = [
        (Edit::Changed("", ""), changed),
        (Edit::Added(""), added),
        (Edit::Removed(None), removed),
    ];
    let counts = (kinds.into_iter())
        .filter(|&(_, count)| count > 0)
        .map(|(edit, count)| {
            let (sign, color) = line_sign(edit, cx);
            h_flex()
                .gap_0p5()
                .child(div().text_color(color).child(sign))
                .child(count.to_string())
        });
    let spoken = if long {
        format!("{label}, {}", counted(lines))
    } else {
        label.to_owned()
    };
    h_flex()
        .id("review-caption")
        .role(Role::Label)
        .aria_label(SharedString::from(spoken))
        .flex_wrap()
        .justify_between()
        .gap_x_3()
        .text_sm()
        .child(div().font_weight(FontWeight::MEDIUM).child(label))
        .when(long, |caption| {
            caption.child(
                h_flex()
                    .gap_3()
                    .text_color(theme.muted_foreground)
                    .font_family(theme.mono_font_family.clone())
                    .font_features(tabular_figures())
                    .children(counts),
            )
        })
}

/// The lines in a frame, as a list named `label`; values get `room` characters beside the path.
fn line_list(lines: &[Line], label: &'static str, room: Option<usize>, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    v_flex()
        .id("review-lines")
        .role(Role::List)
        .aria_label(label)
        .gap_1()
        .px_3()
        .py_2()
        .border_1()
        .border_color(theme.border)
        .rounded(theme.radius)
        .text_sm()
        .font_family(theme.mono_font_family.clone())
        .children(
            lines
                .iter()
                .enumerate()
                .map(|(ix, line)| line_row(ix, line, room, cx)),
        )
}

/// The sign of a line that makes `edit`, and its colour.
fn line_sign(edit: Edit<'_>, cx: &App) -> (&'static str, Hsla) {
    let theme = cx.theme();
    match edit {
        Edit::Changed(..) => ("~", theme.muted_foreground),
        Edit::Added(_) => ("+", theme.success),
        Edit::Removed(_) => ("−", theme.danger),
    }
}

/// One line: its sign, its path and its values, on one row or stacked (see [`stacked`]).
fn line_row(ix: usize, line: &Line, room: Option<usize>, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let (fg, muted) = (theme.foreground, theme.muted_foreground);
    let (sign, sign_color) = line_sign(edit(line), cx);
    let row = h_flex()
        .id(("review-line", ix))
        .role(Role::ListItem)
        .aria_label(SharedString::from(spoken(line)))
        .items_start()
        .gap_2()
        .child(
            div()
                .w(rems(SIGN_WIDTH))
                .flex_none()
                .text_color(sign_color)
                .child(sign),
        );
    let path = div().min_w_0().text_color(fg).child(line.path.clone());
    let arrow = || div().flex_none().text_color(muted).child("→");
    if !stacked(line, room) {
        let values = match edit(line) {
            Edit::Changed(before, after) => h_flex()
                .gap_2()
                .child(div().text_color(muted).child(before.to_owned()))
                .child(arrow())
                .child(div().child(after.to_owned())),
            Edit::Added(after) => h_flex().child(after.to_owned()),
            Edit::Removed(before) => h_flex().children(before.map(|before| {
                div()
                    .text_color(muted)
                    .line_through()
                    .child(before.to_owned())
            })),
        };
        return row
            .child(path.w(rems(PATH_WIDTH)).flex_none())
            .child(values.flex_1().min_w_0().flex_wrap().text_color(fg));
    }
    let values = match edit(line) {
        Edit::Changed(before, after) => {
            v_flex().child(value("before", before, muted, false)).child(
                h_flex()
                    .items_start()
                    .gap_2()
                    .child(arrow())
                    .child(value("after", after, fg, false).flex_1()),
            )
        }
        Edit::Added(after) => v_flex().child(value("after", after, fg, false)),
        Edit::Removed(before) => {
            v_flex().children(before.map(|before| value("before", before, muted, true)))
        }
    };
    row.child(
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_0p5()
            .child(path)
            .child(values.min_w_0()),
    )
}

/// A value on its own row: wrapping, struck through when `removed`, cut with a tooltip of the
/// whole when it is long; the tooltip wraps at `TOOLTIP_WIDTH`.
fn value(id: &'static str, text: &str, color: Hsla, removed: bool) -> Stateful<Div> {
    let whole = SharedString::from(text.to_owned());
    let tooltip = whole.clone();
    div()
        .id(id)
        .min_w_0()
        .whitespace_normal()
        .text_color(color)
        .when(removed, |value| value.line_through())
        .when(clamped(text), |value| {
            value
                .line_clamp(CLAMP_LINES)
                .text_ellipsis()
                .tooltip(move |window, cx| {
                    Tooltip::new(tooltip.clone())
                        .max_w(rems(TOOLTIP_WIDTH))
                        .font_family(cx.theme().mono_font_family.clone())
                        .build(window, cx)
                })
        })
        .child(whole)
}

/// The inputs, each its label, its control and what is wrong with it; `None` without inputs.
fn input_list(shown: &Shown, state: &Entity<Shown>, report: &Report, cx: &App) -> Option<Div> {
    if shown.review.inputs.is_empty() {
        return None;
    }
    let rows = (shown.review.inputs.iter().zip(&shown.controls))
        .enumerate()
        .map(|(ix, (input, control))| {
            v_flex()
                .gap_1()
                .child(div().text_sm().child(input.title.clone()))
                .child(
                    div()
                        .track_focus(&control.slot)
                        .child(control_view(ix, input, control, state, report)),
                )
                .children(input.problem.as_ref().map(|problem| {
                    div()
                        .id(("review-problem", ix))
                        .role(Role::Alert)
                        .aria_label(problem.clone())
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(problem.clone())
                }))
        });
    Some(v_flex().gap_3().children(rows))
}

/// The control of input `ix`, named by its title.
fn control_view(
    ix: usize,
    input: &ReviewInput,
    control: &Control,
    state: &Entity<Shown>,
    report: &Report,
) -> AnyElement {
    let title = input.title.clone();
    match (&control.state, &input.kind) {
        (State::Field(field), InputKind::Number { .. }) => div()
            .w(rems(NUMBER_WIDTH))
            .child(NumberInput::new(field).accessibility_label(title))
            .into_any_element(),
        (State::Field(field), _) => Input::new(field).aria_label(title).into_any_element(),
        (State::Select(select), _) => div()
            .w(rems(CHOICE_WIDTH))
            .child(Select::new(select).accessibility_label(title))
            .into_any_element(),
        (State::Segments(chosen), kind) => {
            let options = match kind {
                InputKind::Choice { options } => options.clone(),
                InputKind::Number { .. } | InputKind::Text => Vec::new(),
            };
            segments(ix, input, chosen, options, state, report)
        }
    }
}

/// A segmented control of `options` with `chosen` checked; a click on another option records it
/// and reports the edit.
fn segments(
    ix: usize,
    input: &ReviewInput,
    chosen: &SharedString,
    options: Vec<SharedString>,
    state: &Entity<Shown>,
    report: &Report,
) -> AnyElement {
    let toggles = (options.iter().enumerate())
        .map(|(o, option)| {
            // The Kit's toggle is named by its tooltip only, not by its label.
            Toggle::new(o)
                .label(option.clone())
                .tooltip(option.clone())
                .checked(option == chosen)
        })
        .collect::<Vec<_>>();
    let (state, report, id) = (state.clone(), report.clone(), input.id.clone());
    div()
        .id(("review-choice", ix))
        .role(Role::Group)
        .aria_label(input.title.clone())
        .child(
            ToggleGroup::new(("review-segments", ix))
                .segmented()
                .single()
                .outline()
                .children(toggles)
                .on_click(move |checks, window, cx| {
                    let Some(text) = picked(checks, &options) else {
                        return;
                    };
                    state.update(cx, |shown, cx| {
                        shown.choose(&id, text.clone());
                        cx.notify();
                    });
                    report(
                        ReviewEvent::Edit {
                            input: id.clone(),
                            text,
                        },
                        window,
                        cx,
                    );
                }),
        )
        .into_any_element()
}

/// The note, the reason it is blocked (or the inputs to correct), and the buttons.
fn footer(review: &Review, slots: &Slots, answer: Answer, shown: &Entity<Shown>, cx: &App) -> Div {
    let theme = cx.theme();
    let on_cancel = answer.clone();
    let cancel = Button::new("review-cancel")
        .label(CANCEL)
        .on_click(move |_, window, cx| on_cancel(ReviewChoice::Cancel, window, cx));
    let shown = shown.clone();
    let confirm = Button::new("review-confirm")
        .label(review.confirm.clone())
        .map(|button| {
            if review.destructive {
                button.danger()
            } else {
                button.primary()
            }
        })
        .disabled(!confirmable(review))
        .on_click(move |_, window, cx| {
            if confirmable(&shown.read(cx).review) {
                answer(ReviewChoice::Confirm, window, cx);
            }
        });
    v_flex()
        .gap_3()
        .when(!review.note.is_empty(), |footer| {
            footer.child(sentence(
                "review-note",
                Role::Label,
                &review.note,
                theme.muted_foreground,
            ))
        })
        .children(
            review
                .blocked
                .as_ref()
                .map(|reason| sentence("review-blocked", Role::Alert, reason, theme.danger)),
        )
        .children(held(review).map(|text| {
            sentence(
                "review-held",
                Role::Status,
                &SharedString::from(text),
                theme.muted_foreground,
            )
        }))
        .child(
            DialogFooter::new()
                .flex_wrap()
                .child(div().track_focus(&slots.cancel).child(cancel))
                .child(div().track_focus(&slots.confirm).child(confirm)),
        )
}

#[cfg(test)]
mod tests {
    use super::{
        Change, Focused, InputKind, Line, REM, Review, ReviewChoice, ReviewInput, VALUE_CHARS,
        WIDTH, clamped, confirmable, counted, enter, held, picked, reuse, segmented, shown_width,
        spoken, stacked, starts_focused, tally, value_chars,
    };

    fn line(path: &str, before: Option<&str>, after: Option<&str>) -> Line {
        Line {
            path: path.to_owned().into(),
            before: before.map(|text| text.to_owned().into()),
            after: after.map(|text| text.to_owned().into()),
        }
    }

    fn review(change: Change, blocked: Option<&str>, destructive: bool) -> Review {
        Review {
            title: "Change Deployment web in shop".into(),
            action: "".into(),
            inputs: vec![],
            change,
            blocked: blocked.map(|reason| reason.to_owned().into()),
            note: "".into(),
            confirm: "Apply".into(),
            destructive,
        }
    }

    #[test]
    fn enter_confirms_only_a_primary_change_that_can_be_confirmed() {
        let ready = || Change::Lines(vec![line("spec.replicas", Some("3"), Some("5"))]);
        let unavailable = Change::Unavailable {
            reason: "The dry run failed.".into(),
            sent: vec![],
        };
        let cases = [
            (review(ready(), None, false), Some(ReviewChoice::Confirm)),
            (
                review(unavailable, None, false),
                Some(ReviewChoice::Confirm),
            ),
            (review(ready(), None, true), None),
            (review(ready(), Some("You may not."), false), None),
            (review(Change::Reading, None, false), None),
        ];
        for (review, choice) in cases {
            assert_eq!(enter(&review, Focused::Nothing), choice, "{review:?}");
        }
    }

    #[test]
    fn enter_on_a_focused_button_is_that_button_unless_it_is_disabled() {
        let delete = review(Change::Lines(vec![]), None, true);
        assert_eq!(
            enter(&delete, Focused::Confirm),
            Some(ReviewChoice::Confirm)
        );
        assert_eq!(enter(&delete, Focused::Cancel), Some(ReviewChoice::Cancel));
        let blocked = review(Change::Lines(vec![]), Some("Another change runs."), false);
        assert_eq!(enter(&blocked, Focused::Confirm), None);
        assert_eq!(enter(&blocked, Focused::Cancel), Some(ReviewChoice::Cancel));
        // The Kit's close button cancels, even where Enter would otherwise confirm.
        let primary = review(Change::Lines(vec![]), None, false);
        assert_eq!(enter(&primary, Focused::Close), Some(ReviewChoice::Cancel));
        let reading = review(Change::Reading, None, false);
        assert_eq!(enter(&reading, Focused::Confirm), None);
    }

    #[test]
    fn a_line_reads_as_a_change_an_addition_or_a_removal() {
        let replicas = line("spec.replicas", Some("3"), Some("5"));
        assert_eq!(spoken(&replicas), "spec.replicas from 3 to 5");
        let tier = line("metadata.labels.tier", None, Some("web"));
        assert_eq!(spoken(&tier), "metadata.labels.tier added web");
        let paused = line("spec.paused", Some("true"), None);
        assert_eq!(spoken(&paused), "spec.paused removed true");
        assert_eq!(
            spoken(&line("spec.paused", None, None)),
            "spec.paused removed"
        );
    }

    #[test]
    fn a_line_stacks_when_its_path_or_values_do_not_fit() {
        let wide = Some(VALUE_CHARS);
        assert!(!stacked(&line("spec.replicas", Some("3"), Some("5")), wide));
        assert!(!stacked(&line("spec.paused", None, None), wide));
        let image = "registry.example.com/shop/web:1.5.0";
        assert!(stacked(&line("spec.image", None, Some(image)), wide));
        assert!(stacked(&line("spec.image", Some(image), None), wide));
        // Each value fits alone; both with the arrow do not.
        let half = "x".repeat(14);
        assert!(stacked(&line("spec.a", Some(&half), Some(&half)), wide));
        let path = "spec.template.spec.containers[0].image";
        assert!(stacked(&line(path, Some("a"), Some("b")), wide));
        assert!(stacked(
            &line("data.script", None, Some("set -e\nrun")),
            wide
        ));
    }

    #[test]
    fn the_kit_keeps_a_dialog_inside_the_window() {
        assert_eq!(shown_width(600., 1280., 16.), 600.);
        assert_eq!(shown_width(600., 500., 16.), 468.);
        assert_eq!(shown_width(600., 20., 16.), 0.);
    }

    #[test]
    fn a_narrower_dialog_or_a_larger_rem_fits_fewer_characters_beside_the_path() {
        assert_eq!(value_chars(WIDTH, REM), Some(VALUE_CHARS));
        assert_eq!(value_chars(500., REM), Some(17));
        assert_eq!(value_chars(WIDTH, 20.), Some(16));
        // Values would have less than `VALUE_MIN` rems: every line stacks.
        assert_eq!(value_chars(420., REM), None);
        let short = line("spec.a", Some(&"x".repeat(10)), Some(&"y".repeat(10)));
        assert!(!stacked(&short, value_chars(WIDTH, REM)));
        assert!(stacked(&short, value_chars(500., REM)));
        let flag = line("spec.paused", Some("true"), Some("false"));
        assert!(!stacked(&flag, value_chars(500., REM)));
        assert!(stacked(&flag, value_chars(420., REM)));
    }

    #[test]
    fn the_caption_counts_lines_by_what_they_do() {
        let lines = [
            line("spec.replicas", Some("3"), Some("5")),
            line("metadata.labels.tier", None, Some("web")),
            line("spec.paused", Some("true"), None),
            line("spec.strategy", None, None),
        ];
        assert_eq!(tally(&lines), (1, 1, 2));
        assert_eq!(counted(&lines), "4 lines: 1 changed, 1 added, 2 removed");
        // A kind without lines is left out.
        assert_eq!(counted(&lines[..2]), "2 lines: 1 changed, 1 added");
    }

    #[test]
    fn the_footer_names_the_inputs_to_correct_unless_a_reason_says_why() {
        let lines = || Change::Lines(vec![line("spec.replicas", Some("3"), Some("5"))]);
        let mut scale = review(lines(), None, false);
        scale.inputs = vec![replicas("5"), input("note", InputKind::Text, "")];
        assert_eq!(held(&scale), None);
        scale.inputs[0].problem = Some("A whole number from 0 to 10.".into());
        scale.inputs[1].problem = Some("Say why.".into());
        assert_eq!(
            held(&scale).as_deref(),
            Some("Correct before confirming: replicas, note.")
        );
        scale.blocked = Some("Another change runs.".into());
        assert_eq!(held(&scale), None);
    }

    #[test]
    fn a_value_is_cut_past_its_characters_or_lines() {
        assert!(!clamped(&"x".repeat(180)));
        assert!(clamped(&"x".repeat(181)));
        assert!(!clamped("a\nb\nc"));
        assert!(clamped("a\nb\nc\nd"));
    }

    fn input(id: &str, kind: InputKind, text: &str) -> ReviewInput {
        ReviewInput {
            id: id.to_owned().into(),
            title: id.to_owned().into(),
            kind,
            text: text.to_owned().into(),
            problem: None,
        }
    }

    fn replicas(text: &str) -> ReviewInput {
        input("replicas", InputKind::Number { min: 0, max: 10 }, text)
    }

    #[test]
    fn an_input_with_a_problem_keeps_the_change_from_being_confirmed() {
        let lines = || Change::Lines(vec![line("spec.replicas", Some("3"), Some("5"))]);
        let mut scale = review(lines(), None, false);
        scale.inputs = vec![replicas("5"), input("note", InputKind::Text, "")];
        assert!(confirmable(&scale));
        scale.inputs[0].problem = Some("A whole number from 0 to 10.".into());
        assert!(!confirmable(&scale));
        assert_eq!(enter(&scale, Focused::Field), None);
        assert_eq!(enter(&scale, Focused::Confirm), None);
        assert_eq!(enter(&scale, Focused::Cancel), Some(ReviewChoice::Cancel));
    }

    #[test]
    fn enter_in_a_field_confirms_as_the_dialog_does_and_a_choice_keeps_its_enter() {
        let lines = || Change::Lines(vec![line("spec.replicas", Some("3"), Some("5"))]);
        let primary = review(lines(), None, false);
        assert_eq!(enter(&primary, Focused::Field), Some(ReviewChoice::Confirm));
        assert_eq!(enter(&primary, Focused::Choice), None);
        assert_eq!(enter(&review(lines(), None, true), Focused::Field), None);
        assert_eq!(
            enter(&review(Change::Reading, None, false), Focused::Field),
            None
        );
    }

    #[test]
    fn a_control_is_kept_whatever_text_a_later_review_brings() {
        let number = InputKind::Number { min: 0, max: 10 };
        let choice = InputKind::Choice {
            options: vec!["Always".into(), "Never".into()],
        };
        let had = [("replicas", &number), ("policy", &choice)];
        // An echo of the edit, an older text that arrived late, and the inputs in a new order.
        let later = [input("policy", choice.clone(), "Never"), replicas("1")];
        assert_eq!(reuse(&had, &later), vec![Some(1), Some(0)]);
        // Other bounds, an input that was not there, and one id twice: new controls.
        let wider = input("replicas", InputKind::Number { min: 0, max: 20 }, "12");
        let note = input("note", InputKind::Text, "");
        assert_eq!(reuse(&had, &[wider, note]), vec![None, None]);
        assert_eq!(
            reuse(&had[..1], &[replicas("3"), replicas("4")]),
            vec![Some(0), Some(0)]
        );
    }

    #[test]
    fn a_choice_is_segments_up_to_its_limit_and_a_select_past_it() {
        let options = |n: usize| (0..n).map(|i| i.to_string().into()).collect::<Vec<_>>();
        assert!(segmented(&options(2)));
        assert!(segmented(&options(4)));
        assert!(!segmented(&options(5)));
    }

    #[test]
    fn a_click_on_the_chosen_segment_picks_nothing() {
        let options = ["Always".into(), "IfNotPresent".into(), "Never".into()];
        assert_eq!(
            picked(&[false, false, true], &options).as_deref(),
            Some("Never")
        );
        assert_eq!(picked(&[false, false, false], &options), None);
    }

    #[test]
    fn the_first_input_that_takes_typing_takes_the_focus() {
        let choice = InputKind::Choice {
            options: vec!["a".into()],
        };
        let image = input("image", InputKind::Text, "web:1.5");
        let container = input("container", choice, "web");
        assert_eq!(starts_focused(&[container.clone(), image]), Some(1));
        assert_eq!(starts_focused(&[container]), None);
        assert_eq!(starts_focused(&[]), None);
    }
}
