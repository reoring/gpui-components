//! Q&A thread: a person asks an assistant about something that stays on the page, and each answer
//! takes minutes and comes from several workers. Earlier exchanges fold to one row each, so the
//! field to ask again stays close; the newest one is open, its answer read as the page's own
//! text with its sources and how it was made folded under it. Pick it instead of `chat-panel`
//! when the thread is one block of a column that holds other things and an answer is worth
//! waiting for; `chat-panel` is a page of its own with a reply that streams and a Stop button.
//!
//! [`QaThread`] is plain data in, events out: the application gives [`Exchange`]s (an ask and
//! its [`Outcome`]: [`Outcome::Working`] with its [`Step`]s, an [`Answer`] with its [`Source`]s
//! and [`Process`], or [`Outcome::Unanswered`] with why) and hears [`QaThreadEvent::Asked`] with
//! what the person asked, [`QaThreadEvent::StepActivated`] when a step that `opens` something
//! was pressed, and [`QaThreadEvent::ErrorDismissed`]. Times, counts and every sentence about
//! state are the application's strings. What is open (which exchanges, sources and processes)
//! is the thread's own reading state; it survives [`QaThread::set_exchanges`].
//!
//! # Use
//!
//! The thread has the height of its content and does not scroll: mount it in a column that does.
//!
//! ```ignore
//! let thread = cx.new(|cx| QaThread::new(window, cx));
//! thread.update(cx, |thread, cx| {
//!     thread.set_heading(Some("Asked the reviewer · 4 of 6".into()), cx);
//!     thread.set_exchanges(exchanges, cx);
//! });
//! cx.subscribe(&thread, |this, thread, event: &QaThreadEvent, cx| match event {
//!     // The field is already cleared. Add the exchange as `Outcome::Working` and replace it
//!     // with `set_exchanges` as the answer comes; or, if the ask is refused, `set_error`
//!     // and put the text back with `set_prompt`.
//!     QaThreadEvent::Asked(text) => this.ask(text.clone(), thread, cx),
//!     QaThreadEvent::StepActivated { exchange, step } => this.open_step(*exchange, step, cx),
//!     QaThreadEvent::ErrorDismissed => {} // the thread already hid the error
//! })
//! .detach();
//! // In render, inside a column that scrolls:
//! div().id("column").size_full().overflow_y_scroll().child(thread.clone())
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up. Icons are from the Kit's default set. While nothing can be asked (a question is
//! being answered, a limit was reached), [`QaThread::set_inert`] says why beside Send.
//!
//! # Adapt
//!
//! - The copy is in constants: `USER_LABEL` (the asker, above each ask), `PLACEHOLDER`,
//!   `SEND`, `SEND_KEYS` (the hint beside Send), `DISMISS`, `ASK_AGAIN` (under an ask that got
//!   no answer), the folded words `WORD_ANSWERED`, `WORD_WORKING` and `WORD_UNANSWERED`,
//!   `SOURCE`/`SOURCES`, the step marks' spoken names and the thread's accessible name `LABEL`.
//! - Times are the application's strings, drawn apart from who asked or answered, in tabular
//!   figures so they line up down the thread.
//! - A source is whatever the application says an answer rests on: a sentence, optionally a
//!   label (a footnote mark, a file) and its evidence (a path and a quoted line). The thread
//!   never cuts one out of the answer's text; give it the sources you have, or none.
//! - A step that `opens` something (a worker's log, its session) is a button that reports
//!   [`QaThreadEvent::StepActivated`]; one that does not is plain text.
//! - The send key: the field asks on [`InputEvent::PressEnter`] with `secondary` set (the
//!   platform's Cmd/Ctrl+Enter); match another `PressEnter` in `new` to change it, and change
//!   `SEND_KEYS` with it. Never make it the plain Enter: an ask can take minutes and may be
//!   counted, and Enter is what ends a line.
//! - Sizes: `STEP_NAME_WIDTH` (the steps' name column), `MARK` (a step's mark), `ASK_CHARS`
//!   (what a folded row lays out of its ask), `FIELD_MIN_ROWS`/`FIELD_MAX_ROWS`.
//!
//! # Keys
//!
//! In the field Enter breaks the line and Cmd+Enter (macOS) or Ctrl+Enter (elsewhere) asks, as
//! Send does; nothing is sent while the field is blank or the thread is inert. A folded row, the
//! head of an open ask, the sources' and the process's disclosures and a step that opens are
//! buttons: Tab reaches them, Enter or Space presses them, and each folding one declares whether
//! it is expanded. Send, the error's dismiss and Ask again are Kit buttons; Ask again puts the
//! unanswered ask back in the field and moves the focus there, so nothing is sent until the
//! person sends it.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, ThemeStyled as _, h_flex,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, ClickEvent, Context, Div, Entity, EventEmitter, FocusHandle,
    FontFeatures, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Role, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, rems,
};

/// The thread's accessible name.
const LABEL: &str = "Questions and answers";
/// Who asked, above each ask.
const USER_LABEL: &str = "You";
const PLACEHOLDER: &str = "Ask a question";
const FIELD_LABEL: &str = "Question";
const SEND: &str = "Send";
/// The key that asks, said beside Send while something can be asked.
const SEND_KEYS: &str = if cfg!(target_os = "macos") {
    "⌘↩ to send"
} else {
    "Ctrl+Enter to send"
};
const DISMISS: &str = "Dismiss";
/// Under an ask that got no answer: puts it back in the field.
const ASK_AGAIN: &str = "Ask again";
/// The word at the end of a folded exchange's row.
const WORD_ANSWERED: &str = "Answered";
const WORD_WORKING: &str = "Working";
const WORD_UNANSWERED: &str = "No answer";
/// The sources' disclosure: `1 source`, `9 sources`.
const SOURCE: &str = "source";
const SOURCES: &str = "sources";
/// A step's mark, as assistive technology says it.
const MARK_WAITING: &str = "waiting";
const MARK_WORKING: &str = "working";
const MARK_DONE: &str = "done";
const MARK_FAILED: &str = "failed";
/// A folded row lays out at most this many characters of its ask; the row cuts it shorter.
const ASK_CHARS: usize = 160;
/// Width of the steps' name column, in rems.
const STEP_NAME_WIDTH: f32 = 6.5;
/// Side of a step's mark, and the height of the line it sits on, in rems.
const MARK: f32 = 1.25;
/// Diameter of a waiting step's ring, in rems.
const RING: f32 = 0.6875;
/// How much of the text colour is mixed into the warning and danger colours where they colour
/// text (the reason, a failed step, the error), so the text reads on the page in every theme.
const TONE_INK: f32 = 0.45;
/// The field grows with its text between these numbers of lines.
const FIELD_MIN_ROWS: usize = 1;
const FIELD_MAX_ROWS: usize = 6;

/// One ask and what came of it. `id` is stable: the open state and element ids are keyed by it.
#[derive(Clone, Debug, PartialEq)]
pub struct Exchange {
    pub id: u64,
    /// The ask as typed, line breaks kept.
    pub asked: SharedString,
    pub asked_at: SharedString,
    pub outcome: Outcome,
}

/// What came of an ask: exactly one per exchange.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// Being answered: a line saying where it is, and the workers' steps.
    Working {
        line: SharedString,
        steps: Vec<Step>,
    },
    Answered(Answer),
    /// No answer came: why, and the steps that were taken.
    Unanswered {
        reason: SharedString,
        steps: Vec<Step>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub by: SharedString,
    pub at: SharedString,
    /// Markdown: what the person asked for. Sources and process are under it, folded.
    pub text: SharedString,
    pub sources: Vec<Source>,
    pub process: Option<Process>,
}

/// How an answer was made: a summary line and the workers' steps.
#[derive(Clone, Debug, PartialEq)]
pub struct Process {
    pub summary: SharedString,
    pub steps: Vec<Step>,
}

/// What an answer rests on.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    /// A short mark before the sentence, e.g. `[1]` or a file name.
    pub label: Option<SharedString>,
    pub text: SharedString,
    /// What is behind it, e.g. a path and a quoted line, drawn in the mono face.
    pub evidence: Option<SharedString>,
}

/// One worker's part.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    /// Unique among the exchange's steps.
    pub id: SharedString,
    pub mark: StepMark,
    pub name: SharedString,
    pub line: SharedString,
    /// What it was asked.
    pub note: Option<SharedString>,
    /// The line it is on now, one line, replaced in place.
    pub live: Option<SharedString>,
    /// Pressing the step opens something: it is a button and reports
    /// [`QaThreadEvent::StepActivated`].
    pub opens: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepMark {
    Waiting,
    Working,
    Done,
    Failed,
}

#[derive(Clone, Debug, PartialEq)]
pub enum QaThreadEvent {
    /// Cmd/Ctrl+Enter or Send with a non-blank field while not inert: the trimmed text. The
    /// field is cleared.
    Asked(SharedString),
    /// A step that `opens` was pressed.
    StepActivated { exchange: u64, step: SharedString },
    /// The error's dismiss was pressed; the thread has hidden the error.
    ErrorDismissed,
}

/// What the person opened or folded, apart from the default (the newest exchange open,
/// sources and processes folded).
#[derive(Clone, Debug, Default, PartialEq)]
struct Reading {
    /// The exchanges the person opened (`true`) or folded (`false`).
    exchanges: HashMap<u64, bool>,
    /// The exchanges whose sources are open.
    sources: HashSet<u64>,
    /// The exchanges whose process is open.
    process: HashSet<u64>,
}

/// A part of the thread that is pressed: its focus handle, its element id and what pressing it
/// does are keyed by it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Control {
    /// A folded row, or the head of an open ask.
    Exchange(u64),
    Sources(u64),
    Process(u64),
    /// A step that opens, under its exchange.
    Step(u64, SharedString),
}

impl Control {
    /// An element id unique in the thread: the exchange's id, then the part (and a step's id).
    fn element_id(&self) -> SharedString {
        match self {
            Control::Exchange(id) => format!("qa-{id}-exchange").into(),
            Control::Sources(id) => format!("qa-{id}-sources").into(),
            Control::Process(id) => format!("qa-{id}-process").into(),
            Control::Step(id, step) => format!("qa-{id}-step-{step}").into(),
        }
    }
}

pub struct QaThread {
    exchanges: Vec<Exchange>,
    heading: Option<SharedString>,
    inert: Option<SharedString>,
    error: Option<SharedString>,
    reading: Reading,
    /// One per control of the current exchanges, kept across `set_exchanges`.
    focus: HashMap<Control, FocusHandle>,
    field: Entity<TextareaState>,
    _field_events: Subscription,
}

impl EventEmitter<QaThreadEvent> for QaThread {}

impl QaThread {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(FIELD_MIN_ROWS, FIELD_MAX_ROWS)
                .placeholder(PLACEHOLDER)
        });
        let _field_events = cx.subscribe_in(
            &field,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                // Plain Enter breaks the line; the platform's secondary Enter asks.
                InputEvent::PressEnter {
                    secondary: true, ..
                } => this.ask(window, cx),
                // Send is enabled only while there is something to send.
                InputEvent::Change => cx.notify(),
                _ => {}
            },
        );
        Self {
            exchanges: Vec::new(),
            heading: None,
            inert: None,
            error: None,
            reading: Reading::default(),
            focus: HashMap::new(),
            field,
            _field_events,
        }
    }

    /// Replace the exchanges, oldest first. What the person opened or folded stays so while its
    /// exchange is there; a new newest exchange opens without closing what the person opened.
    pub fn set_exchanges(&mut self, exchanges: Vec<Exchange>, cx: &mut Context<Self>) {
        self.reading = kept_reading(&self.reading, &exchanges);
        self.exchanges = exchanges;
        let mut kept = std::mem::take(&mut self.focus);
        self.focus = controls(&self.exchanges)
            .into_iter()
            .map(|control| {
                let handle = kept
                    .remove(&control)
                    .unwrap_or_else(|| cx.focus_handle().tab_stop(true));
                (control, handle)
            })
            .collect();
        cx.notify();
    }

    /// The line above the thread, e.g. "Asked the reviewer · 4 of 6"; `None` draws none.
    pub fn set_heading(&mut self, heading: Option<SharedString>, cx: &mut Context<Self>) {
        self.heading = heading;
        cx.notify();
    }

    /// Nothing can be asked now, and why (said beside Send); `None` lets the person ask again.
    pub fn set_inert(&mut self, why: Option<SharedString>, cx: &mut Context<Self>) {
        self.inert = why;
        cx.notify();
    }

    /// A refused ask, shown under the field with a dismiss; `None` hides it.
    pub fn set_error(&mut self, error: Option<SharedString>, cx: &mut Context<Self>) {
        self.error = error;
        cx.notify();
    }

    /// Put text into the field, e.g. an ask that was refused.
    pub fn set_prompt(&mut self, text: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.field
            .update(cx, |field, cx| field.set_value(text, window, cx));
    }

    /// Open or fold an exchange, as the person would. Ignored for an id that is not there.
    pub fn set_exchange_open(&mut self, id: u64, open: bool, cx: &mut Context<Self>) {
        if self.has(id) {
            self.reading.exchanges.insert(id, open);
            cx.notify();
        }
    }

    /// Open or fold an answer's sources. Ignored for an id that is not there.
    pub fn set_sources_open(&mut self, id: u64, open: bool, cx: &mut Context<Self>) {
        if self.has(id) {
            set_member(&mut self.reading.sources, id, open);
            cx.notify();
        }
    }

    /// Open or fold an answer's process. Ignored for an id that is not there.
    pub fn set_process_open(&mut self, id: u64, open: bool, cx: &mut Context<Self>) {
        if self.has(id) {
            set_member(&mut self.reading.process, id, open);
            cx.notify();
        }
    }

    fn has(&self, id: u64) -> bool {
        self.exchanges.iter().any(|exchange| exchange.id == id)
    }

    fn exchange_open(&self, id: u64) -> bool {
        is_open(id, default_open(&self.exchanges), &self.reading.exchanges)
    }

    fn press(&mut self, control: &Control, cx: &mut Context<Self>) {
        match control {
            Control::Exchange(id) => {
                let open = self.exchange_open(*id);
                self.set_exchange_open(*id, !open, cx);
            }
            Control::Sources(id) => {
                let open = self.reading.sources.contains(id);
                self.set_sources_open(*id, !open, cx);
            }
            Control::Process(id) => {
                let open = self.reading.process.contains(id);
                self.set_process_open(*id, !open, cx);
            }
            Control::Step(exchange, step) => cx.emit(QaThreadEvent::StepActivated {
                exchange: *exchange,
                step: step.clone(),
            }),
        }
    }

    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = submission(&self.field.read(cx).value(), self.inert.is_some()) else {
            return;
        };
        self.field
            .update(cx, |field, cx| field.set_value("", window, cx));
        cx.emit(QaThreadEvent::Asked(text));
    }

    fn dismiss_error(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        cx.emit(QaThreadEvent::ErrorDismissed);
        cx.notify();
    }

    /// Put the ask of exchange `id` back in the field and focus it, to be sent again or changed
    /// first. Ignored for an id that is not there.
    fn ask_again(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asked) = self
            .exchanges
            .iter()
            .find(|exchange| exchange.id == id)
            .map(|exchange| exchange.asked.clone())
        else {
            return;
        };
        self.field.update(cx, |field, cx| {
            field.set_value(asked, window, cx);
            field.focus(window, cx);
        });
        cx.notify();
    }
}

/// `tone` (the warning or danger colour) for text on the page: `TONE_INK` of the text colour is
/// mixed in, so a light yellow darkens on a light page and lightens on a dark one.
fn text_tone(tone: Hsla, cx: &App) -> Hsla {
    tone.blend(cx.theme().foreground.opacity(TONE_INK))
}

/// Figures of equal width, so times line up down the thread.
fn tabular_figures() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

fn set_member(set: &mut HashSet<u64>, id: u64, member: bool) {
    if member {
        set.insert(id);
    } else {
        set.remove(&id);
    }
}

/// The exchange that is open unless the person said otherwise: the newest (the last).
fn default_open(exchanges: &[Exchange]) -> Option<u64> {
    exchanges.last().map(|exchange| exchange.id)
}

/// Whether exchange `id` is open: the person's choice for it if there is one, else whether it is
/// the default.
fn is_open(id: u64, default: Option<u64>, choices: &HashMap<u64, bool>) -> bool {
    choices.get(&id).copied().unwrap_or(default == Some(id))
}

/// The reading state for a new list of exchanges: choices for exchanges that are gone are
/// dropped, the rest kept as they were. The default is not a choice, so a new newest exchange
/// opens by itself while what the person opened or folded stays so.
fn kept_reading(reading: &Reading, exchanges: &[Exchange]) -> Reading {
    let ids: HashSet<u64> = exchanges.iter().map(|exchange| exchange.id).collect();
    let keep = |set: &HashSet<u64>| set.iter().copied().filter(|id| ids.contains(id)).collect();
    Reading {
        exchanges: reading
            .exchanges
            .iter()
            .filter(|(id, _)| ids.contains(id))
            .map(|(id, open)| (*id, *open))
            .collect(),
        sources: keep(&reading.sources),
        process: keep(&reading.process),
    }
}

/// The word at the end of a folded exchange's row.
fn folded_word(outcome: &Outcome) -> &'static str {
    match outcome {
        Outcome::Working { .. } => WORD_WORKING,
        Outcome::Answered(_) => WORD_ANSWERED,
        Outcome::Unanswered { .. } => WORD_UNANSWERED,
    }
}

/// The sources' disclosure: `1 source`, `9 sources`.
fn sources_line(count: usize) -> SharedString {
    let noun = if count == 1 { SOURCE } else { SOURCES };
    format!("{count} {noun}").into()
}

/// An ask on one line for a folded row: line breaks and runs of blank space become one space,
/// and at most `ASK_CHARS` characters are kept (the row cuts it with an ellipsis).
fn ask_line(asked: &str) -> SharedString {
    let mut line = String::new();
    for (n, word) in asked.split_whitespace().enumerate() {
        if n > 0 {
            line.push(' ');
        }
        line.push_str(word);
        if line.chars().count() >= ASK_CHARS {
            break;
        }
    }
    line.chars().take(ASK_CHARS).collect::<String>().into()
}

/// What the field asks: its text without surrounding blank space, if any is left and the thread
/// is not inert.
fn submission(field: &str, inert: bool) -> Option<SharedString> {
    let text = field.trim();
    (!inert && !text.is_empty()).then(|| SharedString::from(text.to_owned()))
}

/// Every control of `exchanges` that takes the focus, whether it is drawn now or not.
fn controls(exchanges: &[Exchange]) -> Vec<Control> {
    let mut controls = Vec::new();
    for exchange in exchanges {
        let id = exchange.id;
        controls.push(Control::Exchange(id));
        let steps = match &exchange.outcome {
            Outcome::Working { steps, .. } | Outcome::Unanswered { steps, .. } => steps.as_slice(),
            Outcome::Answered(answer) => {
                if !answer.sources.is_empty() {
                    controls.push(Control::Sources(id));
                }
                match &answer.process {
                    Some(process) => {
                        controls.push(Control::Process(id));
                        process.steps.as_slice()
                    }
                    None => &[],
                }
            }
        };
        controls.extend(
            steps
                .iter()
                .filter(|step| step.opens)
                .map(|step| Control::Step(id, step.id.clone())),
        );
    }
    controls
}

impl QaThread {
    /// A button for `control` on `base`: the role, its name, its expanded state when it folds
    /// something, the focus and its ring, and pressing it (a click, or Enter or Space while it
    /// has the focus).
    fn pressable(
        &self,
        base: Div,
        control: Control,
        label: SharedString,
        expanded: Option<bool>,
        window: &Window,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let focus = self.focus.get(&control);
        let focused = focus.is_some_and(|focus| focus.is_focused(window));
        base.id(control.element_id())
            .role(Role::Button)
            .aria_label(label)
            .when_some(expanded, |button, expanded| button.aria_expanded(expanded))
            .when_some(focus, |button, focus| button.track_focus(focus))
            .cursor_pointer()
            .rounded(cx.theme().radius)
            .when(focused, |button| button.focus_ring_style(window, cx))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.press(&control, cx)))
    }

    /// A folded exchange: chevron, when, the ask on one line, and the outcome's word, with a
    /// spinner while it is being answered and a warning mark when no answer came.
    fn folded_row(&self, exchange: &Exchange, window: &Window, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let ask = ask_line(&exchange.asked);
        let word = folded_word(&exchange.outcome);
        let label = SharedString::from(format!("{} {ask}, {word}", exchange.asked_at));
        let base = h_flex()
            .w_full()
            .gap_2()
            .px_3()
            .py_1()
            .hover(|style| style.bg(theme.list_hover));
        self.pressable(
            base,
            Control::Exchange(exchange.id),
            label,
            Some(false),
            window,
            cx,
        )
        .child(
            Icon::new(IconName::ChevronRight)
                .xsmall()
                .text_color(theme.muted_foreground),
        )
        .child(
            div()
                .flex_shrink_0()
                .text_xs()
                .font_features(tabular_figures())
                .text_color(theme.muted_foreground)
                .child(exchange.asked_at.clone()),
        )
        .child(div().flex_1().min_w_0().truncate().text_sm().child(ask))
        .child(
            h_flex()
                .flex_shrink_0()
                .gap_1()
                .text_xs()
                .text_color(theme.muted_foreground)
                .map(|word_line| match &exchange.outcome {
                    Outcome::Working { .. } => {
                        word_line.child(Spinner::new().xsmall().color(theme.muted_foreground))
                    }
                    Outcome::Unanswered { .. } => word_line.child(
                        Icon::new(IconName::CircleAlert)
                            .xsmall()
                            .text_color(text_tone(theme.warning, cx)),
                    ),
                    Outcome::Answered(_) => word_line,
                })
                .child(word),
        )
        .into_any_element()
    }

    /// An open exchange: the ask on the muted fill (its head folds it), then the outcome: the
    /// answer, the line saying where the answering is beside a spinner, or why no answer came
    /// with Ask again.
    fn open_exchange(
        &self,
        exchange: &Exchange,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let id = exchange.id;
        let head_label = SharedString::from(format!("{USER_LABEL} {}", exchange.asked_at));
        let head = h_flex()
            .self_start()
            .gap_1p5()
            .text_xs()
            .text_color(theme.muted_foreground)
            .hover(|style| style.text_color(theme.foreground));
        let ask = v_flex()
            .gap_1()
            .p_3()
            .rounded(theme.radius)
            .bg(theme.muted)
            .child(
                self.pressable(
                    head,
                    Control::Exchange(id),
                    head_label,
                    Some(true),
                    window,
                    cx,
                )
                .child(Icon::new(IconName::ChevronDown).xsmall())
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.foreground)
                        .child(USER_LABEL),
                )
                .child(
                    div()
                        .font_features(tabular_figures())
                        .child(exchange.asked_at.clone()),
                ),
            )
            .child(
                div()
                    .whitespace_normal()
                    .font_weight(FontWeight::MEDIUM)
                    .child(exchange.asked.clone()),
            );
        let outcome = match &exchange.outcome {
            Outcome::Working { line, steps } => v_flex()
                .gap_2()
                .child(
                    h_flex()
                        .id(SharedString::from(format!("qa-{id}-status")))
                        .role(Role::Status)
                        .aria_label(line.clone())
                        .w_full()
                        .items_start()
                        .gap_2()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(
                            div()
                                .flex_shrink_0()
                                .size(rems(MARK))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(Spinner::new().xsmall().color(theme.muted_foreground)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .whitespace_normal()
                                .child(line.clone()),
                        ),
                )
                .child(self.steps(id, steps, window, cx))
                .into_any_element(),
            Outcome::Unanswered { reason, steps } => v_flex()
                .gap_2()
                .child(
                    h_flex()
                        .w_full()
                        .items_start()
                        .gap_2()
                        .child(
                            h_flex()
                                .id(SharedString::from(format!("qa-{id}-status")))
                                .role(Role::Status)
                                .aria_label(reason.clone())
                                .flex_1()
                                .min_w_0()
                                .items_start()
                                .gap_2()
                                .text_sm()
                                .text_color(text_tone(theme.warning, cx))
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .size(rems(MARK))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .child(Icon::new(IconName::CircleAlert).xsmall()),
                                )
                                .child(div().min_w_0().whitespace_normal().child(reason.clone())),
                        )
                        .child(
                            Button::new(SharedString::from(format!("qa-{id}-ask-again")))
                                .ghost()
                                .xsmall()
                                .icon(IconName::RotateCw)
                                .label(ASK_AGAIN)
                                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    this.ask_again(id, window, cx)
                                })),
                        ),
                )
                .child(self.steps(id, steps, window, cx))
                .into_any_element(),
            Outcome::Answered(answer) => self.answer(id, answer, window, cx),
        };
        v_flex()
            .id(SharedString::from(format!("qa-{id}")))
            .role(Role::Group)
            .aria_label(ask_line(&exchange.asked))
            .w_full()
            .gap_3()
            .py_2()
            .child(ask)
            .child(outcome)
            .into_any_element()
    }

    /// An answer: who and when, the text on the page's ground, then its two disclosures.
    fn answer(&self, id: u64, answer: &Answer, window: &Window, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let sources_open = self.reading.sources.contains(&id);
        let process_open = self.reading.process.contains(&id);
        v_flex()
            .w_full()
            .gap_2()
            .child(
                h_flex()
                    .gap_1p5()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.foreground)
                            .child(answer.by.clone()),
                    )
                    .child(
                        div()
                            .font_features(tabular_figures())
                            .child(answer.at.clone()),
                    ),
            )
            .child(
                TextView::markdown(
                    SharedString::from(format!("qa-{id}-answer")),
                    answer.text.clone(),
                )
                .selectable(true)
                .w_full(),
            )
            .child(
                v_flex()
                    .w_full()
                    .items_start()
                    .gap_1()
                    .when(!answer.sources.is_empty(), |list| {
                        let line = sources_line(answer.sources.len());
                        list.child(self.disclosure(
                            Control::Sources(id),
                            line,
                            sources_open,
                            window,
                            cx,
                        ))
                        .when(sources_open, |list| {
                            list.child(self.sources(id, &answer.sources, cx))
                        })
                    })
                    .when_some(answer.process.as_ref(), |list, process| {
                        list.child(self.disclosure(
                            Control::Process(id),
                            process.summary.clone(),
                            process_open,
                            window,
                            cx,
                        ))
                        .when(process_open, |list| {
                            list.child(self.steps(id, &process.steps, window, cx))
                        })
                    }),
            )
            .into_any_element()
    }

    /// A caption-size, muted button with a chevron that folds what follows it.
    fn disclosure(
        &self,
        control: Control,
        label: SharedString,
        open: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let base = h_flex()
            .max_w_full()
            .gap_1()
            .px_3()
            .py_0p5()
            .text_xs()
            .text_color(theme.muted_foreground)
            .hover(|style| style.bg(theme.list_hover).text_color(theme.foreground));
        let chevron = if open {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        self.pressable(base, control, label.clone(), Some(open), window, cx)
            .child(Icon::new(chevron).xsmall())
            .child(div().min_w_0().whitespace_normal().child(label))
            .into_any_element()
    }

    /// The open sources: each its label and sentence, the evidence under it on the muted fill.
    fn sources(&self, id: u64, sources: &[Source], cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let rows = sources.iter().enumerate().map(|(n, source)| {
            v_flex()
                .id(SharedString::from(format!("qa-{id}-source-{n}")))
                .role(Role::Group)
                .aria_label(source.text.clone())
                .w_full()
                .gap_1()
                .child(
                    h_flex()
                        .w_full()
                        .items_start()
                        .gap_2()
                        .when_some(source.label.clone(), |row, label| {
                            row.child(
                                div()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .line_height(rems(MARK))
                                    .font_family(theme.mono_font_family.clone())
                                    .text_color(theme.muted_foreground)
                                    .child(label),
                            )
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_sm()
                                .whitespace_normal()
                                .child(source.text.clone()),
                        ),
                )
                .when_some(source.evidence.clone(), |row, evidence| {
                    row.child(
                        div()
                            .w_full()
                            .px_2()
                            .py_1p5()
                            .rounded(theme.radius)
                            .bg(theme.muted)
                            .text_xs()
                            .font_family(theme.mono_font_family.clone())
                            .whitespace_normal()
                            .child(evidence),
                    )
                })
        });
        v_flex()
            .w_full()
            .gap_3()
            .pl_1p5()
            .pt_1()
            .pb_2()
            .children(rows)
            .into_any_element()
    }

    fn steps(&self, id: u64, steps: &[Step], window: &Window, cx: &Context<Self>) -> AnyElement {
        v_flex()
            .w_full()
            .gap_0p5()
            .children(steps.iter().map(|step| self.step(id, step, window, cx)))
            .into_any_element()
    }

    /// A step: its mark, its name in a fixed column, its line wrapped, and under the line its
    /// note and live line. A step that opens is a button with a hover fill.
    fn step(&self, id: u64, step: &Step, window: &Window, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let failed = step.mark == StepMark::Failed;
        let ink = if failed {
            text_tone(theme.danger, cx)
        } else {
            theme.foreground
        };
        let (mark, spoken) = match step.mark {
            StepMark::Waiting => (
                div()
                    .size(rems(RING))
                    .rounded(theme.radius_full())
                    .border_1()
                    .border_color(theme.muted_foreground)
                    .into_any_element(),
                MARK_WAITING,
            ),
            StepMark::Working => (
                Spinner::new()
                    .xsmall()
                    .color(theme.foreground)
                    .into_any_element(),
                MARK_WORKING,
            ),
            StepMark::Done => (
                Icon::new(IconName::CircleCheck)
                    .xsmall()
                    .text_color(theme.success)
                    .into_any_element(),
                MARK_DONE,
            ),
            StepMark::Failed => (
                Icon::new(IconName::CircleX)
                    .xsmall()
                    .text_color(theme.danger)
                    .into_any_element(),
                MARK_FAILED,
            ),
        };
        let caption = |text: SharedString| {
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let base = h_flex()
            .w_full()
            .items_start()
            .gap_2()
            .px_2()
            .py_1()
            .text_sm()
            .child(
                div()
                    .flex_shrink_0()
                    .size(rems(MARK))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(mark),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .w(rems(STEP_NAME_WIDTH))
                    .line_height(rems(MARK))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(ink)
                    .whitespace_normal()
                    .child(step.name.clone()),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        div()
                            .text_xs()
                            .line_height(rems(MARK))
                            .font_family(theme.mono_font_family.clone())
                            .text_color(ink)
                            .whitespace_normal()
                            .child(step.line.clone()),
                    )
                    .when_some(step.note.clone(), |column, note| {
                        column.child(caption(note).whitespace_normal())
                    })
                    .when_some(step.live.clone(), |column, live| {
                        column.child(
                            caption(live)
                                .truncate()
                                .font_family(theme.mono_font_family.clone()),
                        )
                    }),
            );
        if step.opens {
            let label = SharedString::from(format!("{}, {spoken}: {}", step.name, step.line));
            let control = Control::Step(id, step.id.clone());
            self.pressable(
                base.hover(|style| style.bg(theme.list_hover)),
                control,
                label,
                None,
                window,
                cx,
            )
            .into_any_element()
        } else {
            base.id(SharedString::from(format!("qa-{id}-step-{}", step.id)))
                .into_any_element()
        }
    }

    /// The field and Send, the inert sentence or the send key beside Send, the error under them.
    fn field(&self, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let inert = self.inert.is_some();
        let blank = submission(&self.field.read(cx).value(), false).is_none();
        let beside = self
            .inert
            .clone()
            .unwrap_or_else(|| SharedString::from(SEND_KEYS));
        v_flex()
            .w_full()
            .gap_2()
            .pt_2()
            .child(Textarea::new(&self.field).aria_label(FIELD_LABEL))
            .child(
                h_flex()
                    .w_full()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .whitespace_normal()
                            .child(beside),
                    )
                    .child(
                        Button::new("qa-send")
                            .primary()
                            .small()
                            .icon(IconName::ArrowUp)
                            .label(SEND)
                            .disabled(blank || inert)
                            .on_click(
                                cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.ask(window, cx)
                                }),
                            ),
                    ),
            )
            .when_some(self.error.clone(), |column, error| {
                column.child(
                    h_flex()
                        .w_full()
                        .items_start()
                        .gap_2()
                        .text_sm()
                        .text_color(text_tone(theme.danger, cx))
                        .child(
                            div()
                                .flex_shrink_0()
                                .size(rems(MARK))
                                .flex()
                                .items_center()
                                .child(Icon::new(IconName::CircleAlert).xsmall()),
                        )
                        .child(div().flex_1().min_w_0().whitespace_normal().child(error))
                        .child(
                            Button::new("qa-error-dismiss")
                                .ghost()
                                .xsmall()
                                .icon(IconName::Close)
                                .tooltip(DISMISS)
                                .accessibility_label(DISMISS)
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.dismiss_error(cx)
                                })),
                        ),
                )
            })
            .into_any_element()
    }
}

impl Render for QaThread {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let default = default_open(&self.exchanges);
        let exchanges = self.exchanges.iter().map(|exchange| {
            if is_open(exchange.id, default, &self.reading.exchanges) {
                self.open_exchange(exchange, window, cx)
            } else {
                self.folded_row(exchange, window, cx)
            }
        });
        v_flex()
            .id("qa-thread")
            .role(Role::Group)
            .aria_label(LABEL)
            .w_full()
            .gap_1()
            .when_some(self.heading.clone(), |thread, heading| {
                thread.child(
                    div()
                        .id("qa-thread-heading")
                        .role(Role::Heading)
                        .aria_level(2)
                        .aria_label(heading.clone())
                        .pb_1()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(heading),
                )
            })
            .children(exchanges.collect::<Vec<_>>())
            .child(self.field(cx))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::{
        Answer, Exchange, Outcome, Reading, SharedString, ask_line, default_open, folded_word,
        is_open, kept_reading, sources_line, submission,
    };

    fn exchange(id: u64, outcome: Outcome) -> Exchange {
        Exchange {
            id,
            asked: "Why?".into(),
            asked_at: "10:42".into(),
            outcome,
        }
    }

    fn answered(id: u64) -> Exchange {
        exchange(
            id,
            Outcome::Answered(Answer {
                by: "Reviewer".into(),
                at: "10:44".into(),
                text: "Because.".into(),
                sources: Vec::new(),
                process: None,
            }),
        )
    }

    fn open_ids(exchanges: &[Exchange], reading: &Reading) -> Vec<u64> {
        let default = default_open(exchanges);
        exchanges
            .iter()
            .map(|exchange| exchange.id)
            .filter(|id| is_open(*id, default, &reading.exchanges))
            .collect()
    }

    #[test]
    fn the_newest_exchange_is_open_by_default() {
        assert_eq!(default_open(&[]), None);
        assert_eq!(
            default_open(&[answered(4), answered(9), answered(2)]),
            Some(2)
        );
    }

    #[test]
    fn a_choice_wins_over_the_default() {
        let choices = HashMap::from([(1, true), (3, false)]);
        assert!(is_open(1, Some(3), &choices));
        assert!(!is_open(3, Some(3), &choices));
        assert!(is_open(5, Some(5), &choices));
        assert!(!is_open(2, Some(3), &choices));
        assert!(!is_open(2, None, &HashMap::new()));
    }

    #[test]
    fn choices_for_exchanges_that_are_gone_are_dropped() {
        let reading = Reading {
            exchanges: HashMap::from([(1, true), (2, false)]),
            sources: [1, 2].into(),
            process: [2, 3].into(),
        };
        let kept = kept_reading(&reading, &[answered(2), answered(3)]);
        assert_eq!(kept.exchanges, HashMap::from([(2, false)]));
        assert_eq!(kept.sources, [2].into());
        assert_eq!(kept.process, [2, 3].into());
    }

    #[test]
    fn a_new_newest_exchange_opens_without_closing_what_was_opened() {
        let mut exchanges = vec![answered(1), answered(2)];
        let mut reading = Reading::default();
        reading.exchanges.insert(1, true);
        assert_eq!(open_ids(&exchanges, &reading), [1, 2]);
        exchanges.push(answered(3));
        reading = kept_reading(&reading, &exchanges);
        assert_eq!(open_ids(&exchanges, &reading), [1, 3]);
    }

    #[test]
    fn a_folded_newest_exchange_stays_folded_when_a_newer_one_comes() {
        let mut exchanges = vec![answered(1), answered(2)];
        let mut reading = Reading::default();
        reading.exchanges.insert(2, false);
        assert!(open_ids(&exchanges, &reading).is_empty());
        exchanges.push(answered(3));
        reading = kept_reading(&reading, &exchanges);
        assert_eq!(open_ids(&exchanges, &reading), [3]);
    }

    #[test]
    fn a_folded_exchange_ends_with_its_outcome_word() {
        let working = Outcome::Working {
            line: "Reading".into(),
            steps: Vec::new(),
        };
        let unanswered = Outcome::Unanswered {
            reason: "Timed out".into(),
            steps: Vec::new(),
        };
        assert_eq!(folded_word(&working), "Working");
        assert_eq!(folded_word(&answered(1).outcome), "Answered");
        assert_eq!(folded_word(&unanswered), "No answer");
    }

    #[test]
    fn the_sources_line_counts_them() {
        assert_eq!(sources_line(1), "1 source");
        assert_eq!(sources_line(9), "9 sources");
        assert_eq!(sources_line(0), "0 sources");
    }

    #[test]
    fn an_ask_is_one_line_in_a_folded_row() {
        assert_eq!(
            ask_line("  Why was\n\nthe   timeout\traised?\n"),
            "Why was the timeout raised?"
        );
        assert_eq!(ask_line(""), "");
        let long = "word ".repeat(100);
        assert_eq!(ask_line(&long).chars().count(), super::ASK_CHARS);
    }

    #[test]
    fn blank_or_inert_fields_ask_nothing_and_text_is_trimmed() {
        assert_eq!(submission("", false), None);
        assert_eq!(submission(" \n\t ", false), None);
        assert_eq!(submission("Why?", true), None);
        assert_eq!(
            submission("\n  Why the\nretry?  \n", false),
            Some(SharedString::from("Why the\nretry?"))
        );
    }
}
