//! Chat panel: an assistant conversation over plain messages, with the reply in progress, the
//! context chips the next request carries, and a prompt that turns Send into Stop while a request
//! is in flight.
//!
//! The transcript is the Kit's `MessageScroller` (virtualised, follows the latest row, offers to
//! jump back to it once you scroll away) of Kit `Message` rows: your messages as typed in a muted
//! `Bubble` on the trailing edge, the assistant's as Markdown (`TextView`) in a ghost bubble on
//! the leading edge. Each sits under a header that names the speaker ("You" / "Assistant") and,
//! apart from it, the time the application gave, so neither depends on colour. While a request is
//! in flight the reply row ends in a "Thinking…" / "Writing…" status (Kit `ShimmerText`, static
//! under reduced motion). A reply the person stopped ends in "Stopped"; a request that failed
//! ends in what went wrong and, under the last message, Retry. The prompt is a Kit `Textarea`;
//! the chips are Kit `Tag`s. The panel never talks to a model: it emits what the user asked for
//! and the application feeds the conversation back in.
//!
//! # Use
//!
//! ```ignore
//! let panel = cx.new(|cx| ChatPanel::new("Ollama · llama3.1", window, cx));
//! cx.subscribe(&panel, |this, panel, event: &ChatPanelEvent, cx| match event {
//!     ChatPanelEvent::Submit(prompt) => {
//!         panel.update(cx, |panel, cx| {
//!             panel.push_message(ChatMessage::user(prompt.clone()).with_time("10:42"), cx);
//!             panel.begin_reply(cx);
//!         });
//!         // later: append_reply(delta), then end_reply(false), or fail_reply(error)
//!         this.ask(prompt.clone(), cx);
//!     }
//!     ChatPanelEvent::Stop => this.cancel(cx), // then end_reply(true)
//!     // Ask again for the failed reply at the end of the transcript, e.g. drop it with
//!     // set_messages(messages without it), then begin_reply.
//!     ChatPanelEvent::Retry => this.retry(cx),
//!     ChatPanelEvent::RemoveChip(index) => this.remove_context(*index, cx), // then set_context
//!     ChatPanelEvent::AddContext => this.pick_context(cx),
//!     ChatPanelEvent::NewConversation => this.clear(cx), // then set_messages(Vec::new())
//! })
//! .detach();
//! // In render, inside a parent with a definite size (a dock panel, a column):
//! div().size_full().child(panel.clone())
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up.
//!
//! # Adapt
//!
//! - `USER_LABEL`, `ASSISTANT_LABEL`, `PLACEHOLDER`, `EMPTY_TITLE`, `EMPTY_DESCRIPTION`,
//!   `STOPPED`, `RETRY` and the spoken reply states `THINKING_STATUS` / `WRITING_STATUS`: the
//!   copy.
//! - [`ChatMessage::time`] and [`ChatPanel::set_reply_time`]: the application formats times;
//!   the panel reads no clock. Leave them `None` to draw none.
//! - [`ContextChip`]: what a chip says; `warning` marks a context item that was cut or failed.
//! - To show tool calls or edit proposals, give [`ChatMessage`] a kind and render it in
//!   `message_row`.
//! - A request that fails: [`ChatPanel::fail_reply`] keeps what came and says why; put the
//!   prompt back with [`ChatPanel::set_prompt`] if the application prefers editing to Retry.
//!
//! # Keys
//!
//! In the prompt, Enter submits (nothing happens while it is blank or a request is in flight)
//! and Shift+Enter breaks the line. The prompt keeps its text when Enter is ignored. Stop,
//! Send, Retry and the transcript's jump to the latest message are Kit buttons.

use std::sync::Arc;

use gpui_kit::component::bubble::{Bubble, BubbleVariant};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle};
use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::component::message::{
    Message, MessageAlignment, MessageContent, MessageFooter, MessageHeader,
};
use gpui_kit::component::message_scroller::{MessageScroller, MessageScrollerState};
use gpui_kit::component::shimmer::ShimmerText;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Div, ElementId, Entity, EventEmitter, FontFeatures,
    FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render, Role as AxRole,
    SharedString, Stateful, StatefulInteractiveElement as _, StyleRefinement, Styled as _,
    Subscription, WeakEntity, Window, div,
};

const USER_LABEL: &str = "You";
const ASSISTANT_LABEL: &str = "Assistant";
const PLACEHOLDER: &str = "Ask anything… Shift+Enter for a new line";
const EMPTY_TITLE: &str = "Start a conversation";
const EMPTY_DESCRIPTION: &str = "Ask a question below. Add context to ground the answer.";
/// Under a reply the person cut short.
const STOPPED: &str = "Stopped";
/// Under a failed reply at the end of the transcript.
const RETRY: &str = "Retry";
/// The reply in progress, as drawn and as assistive technology says it.
const THINKING: &str = "Thinking…";
const WRITING: &str = "Writing…";
const THINKING_STATUS: &str = "Assistant is thinking";
const WRITING_STATUS: &str = "Assistant is writing";
/// The prompt grows with its text between these numbers of lines.
const PROMPT_MIN_ROWS: usize = 2;
const PROMPT_MAX_ROWS: usize = 6;

/// Who wrote a message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

/// One message of the conversation.
#[derive(Clone, Debug, PartialEq)]
pub struct ChatMessage {
    pub role: Role,
    /// Markdown for the assistant; for the user, the prompt as typed, shown with its line breaks.
    pub text: SharedString,
    /// When it was written, formatted by the application, e.g. "10:42"; drawn beside the speaker.
    pub time: Option<SharedString>,
    /// The user stopped the request that produced this reply, so it may be cut short.
    pub stopped: bool,
    /// The request that produced this reply failed, and why; the text is what came before.
    pub error: Option<SharedString>,
}

impl ChatMessage {
    pub fn user(text: impl Into<SharedString>) -> Self {
        Self::new(Role::User, text.into())
    }

    pub fn assistant(text: impl Into<SharedString>) -> Self {
        Self::new(Role::Assistant, text.into())
    }

    /// The same message, written at `time` (already formatted).
    pub fn with_time(mut self, time: impl Into<SharedString>) -> Self {
        self.time = Some(time.into());
        self
    }

    fn new(role: Role, text: SharedString) -> Self {
        Self {
            role,
            text,
            time: None,
            stopped: false,
            error: None,
        }
    }
}

/// One item of the context the next request carries.
#[derive(Clone, Debug, PartialEq)]
pub struct ContextChip {
    pub label: SharedString,
    /// Shown after the label in the warning colour, e.g. "truncated".
    pub warning: Option<SharedString>,
}

pub enum ChatPanelEvent {
    /// Enter or Send with a non-blank prompt while idle: the trimmed text. The prompt is cleared.
    Submit(SharedString),
    /// Stop was pressed while a request is in flight.
    Stop,
    /// Retry was pressed under the failed reply that ends the transcript, while idle.
    Retry,
    /// The chip at this index of the last [`ChatPanel::set_context`] list was removed.
    RemoveChip(usize),
    /// "Add context" was pressed.
    AddContext,
    /// "New conversation" was pressed.
    NewConversation,
}

pub struct ChatPanel {
    model_label: SharedString,
    messages: Vec<ChatMessage>,
    /// The reply being streamed; `Some` while a request is in flight, even before its first word.
    reply: Option<SharedString>,
    /// The reply's time, given by [`ChatPanel::set_reply_time`]; it joins the reply's message.
    reply_time: Option<SharedString>,
    chips: Vec<ContextChip>,
    prompt: Entity<TextareaState>,
    scroller: Entity<MessageScrollerState>,
    _prompt_events: Subscription,
}

impl EventEmitter<ChatPanelEvent> for ChatPanel {}

impl ChatPanel {
    /// `model_label` names where requests go, e.g. "Ollama · llama3.1".
    pub fn new(
        model_label: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let prompt = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(PROMPT_MIN_ROWS, PROMPT_MAX_ROWS)
                .submit_on_enter(true)
                .placeholder(PLACEHOLDER)
        });
        let _prompt_events = cx.subscribe_in(
            &prompt,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { shift: false, .. } => this.submit(window, cx),
                // Send is enabled only while there is something to send.
                InputEvent::Change => cx.notify(),
                _ => {}
            },
        );
        Self {
            model_label: model_label.into(),
            messages: Vec::new(),
            reply: None,
            reply_time: None,
            chips: Vec::new(),
            prompt,
            scroller: cx.new(|cx| MessageScrollerState::new(0, cx)),
            _prompt_events,
        }
    }

    /// The transcript, without the reply in progress.
    pub fn messages(&self) -> &[ChatMessage] {
        &self.messages
    }

    /// Replace the transcript (a loaded conversation, or an empty one after New conversation).
    /// Where the person has scrolled to stays where it is, unless the transcript empties.
    pub fn set_messages(&mut self, messages: Vec<ChatMessage>, cx: &mut Context<Self>) {
        self.messages = messages;
        self.sync_rows(Remeasure::All, cx);
    }

    pub fn push_message(&mut self, message: ChatMessage, cx: &mut Context<Self>) {
        self.messages.push(message);
        self.sync_rows(Remeasure::Last, cx);
    }

    /// A request is in flight: show the reply row and turn Send into Stop.
    pub fn begin_reply(&mut self, cx: &mut Context<Self>) {
        self.reply = Some(SharedString::default());
        self.reply_time = None;
        self.sync_rows(Remeasure::Last, cx);
    }

    /// The time of the reply in progress, drawn beside "Assistant" and kept by its message.
    pub fn set_reply_time(&mut self, time: Option<SharedString>, cx: &mut Context<Self>) {
        if self.reply.is_some() {
            self.reply_time = time;
            self.sync_rows(Remeasure::Last, cx);
        }
    }

    /// Add streamed text to the reply in progress.
    pub fn append_reply(&mut self, delta: &str, cx: &mut Context<Self>) {
        if let Some(reply) = &mut self.reply {
            *reply = format!("{reply}{delta}").into();
            self.sync_rows(Remeasure::Last, cx);
        }
    }

    /// The request ended and Stop turns back into Send. The reply joins the transcript, marked
    /// when `stopped`; a reply stopped before its first word joins as the mark alone, and one
    /// that ended without a word is dropped.
    pub fn end_reply(&mut self, stopped: bool, cx: &mut Context<Self>) {
        if let Some(text) = self.reply.take() {
            let time = self.reply_time.take();
            if stopped || !text.trim().is_empty() {
                self.messages.push(ChatMessage {
                    time,
                    stopped,
                    ..ChatMessage::assistant(text)
                });
            }
            self.sync_rows(Remeasure::Last, cx);
        }
    }

    /// The request failed: what came of the reply so far joins the transcript with `error`
    /// under it, Stop turns back into Send, and Retry is offered until something follows it.
    /// Also for a request that failed before [`ChatPanel::begin_reply`].
    pub fn fail_reply(&mut self, error: impl Into<SharedString>, cx: &mut Context<Self>) {
        let text = self.reply.take().unwrap_or_default();
        self.messages.push(ChatMessage {
            time: self.reply_time.take(),
            error: Some(error.into()),
            ..ChatMessage::assistant(text)
        });
        self.sync_rows(Remeasure::Last, cx);
    }

    pub fn set_context(&mut self, chips: Vec<ContextChip>, cx: &mut Context<Self>) {
        self.chips = chips;
        cx.notify();
    }

    /// Put text into the prompt, e.g. a submitted prompt whose request failed.
    pub fn set_prompt(&mut self, text: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt
            .update(cx, |prompt, cx| prompt.set_value(text, window, cx));
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.reply.is_some() {
            return;
        }
        let Some(text) = submission(&self.prompt.read(cx).value()) else {
            return;
        };
        self.prompt
            .update(cx, |prompt, cx| prompt.set_value("", window, cx));
        cx.emit(ChatPanelEvent::Submit(text));
    }

    fn row_count(&self) -> usize {
        self.messages.len() + usize::from(self.reply.is_some())
    }

    /// Whether message `ix` offers Retry: it failed, it ends the transcript and nothing is in
    /// flight.
    fn offers_retry(&self, ix: usize) -> bool {
        self.reply.is_none() && ix + 1 == self.messages.len() && self.messages[ix].error.is_some()
    }

    /// Tell the scroller about added, removed or regrown rows. Rows are added and removed at the
    /// end, so the person's place in the transcript stays; only an emptied transcript starts
    /// over at the tail.
    fn sync_rows(&mut self, remeasure: Remeasure, cx: &mut Context<Self>) {
        let rows = self.row_count();
        self.scroller.update(cx, |state, cx| {
            let known = state.item_count();
            if rows == 0 {
                if known > 0 {
                    state.reset(0, cx);
                }
                return;
            }
            if rows > known {
                state.append(rows - known, cx);
            } else if rows < known {
                state.splice(rows..known, 0, cx);
            }
            match remeasure {
                Remeasure::All => state.remeasure(cx),
                // Appending and removing remeasure the new last row themselves.
                Remeasure::Last if rows == known => {
                    state.remeasure_items(rows - 1..rows, cx);
                }
                Remeasure::Last => {}
            }
        });
        cx.notify();
    }
}

/// Which rows may have changed height besides those added or removed.
#[derive(Clone, Copy)]
enum Remeasure {
    /// Only the last: a reply streams, ends or fails there.
    Last,
    /// Any: the transcript was replaced.
    All,
}

/// The text Enter or Send submits: the prompt without surrounding blank space, if any is left.
fn submission(prompt: &str) -> Option<SharedString> {
    let text = prompt.trim();
    (!text.is_empty()).then(|| SharedString::from(text.to_owned()))
}

/// Figures of equal width, so times line up down the transcript.
fn tabular_figures() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// Row `ix` of the transcript: a message, or the reply in progress after the last one.
fn transcript_row(panel: &WeakEntity<ChatPanel>, ix: usize, cx: &App) -> AnyElement {
    let Some(entity) = panel.upgrade() else {
        return div().into_any_element();
    };
    let state = entity.read(cx);
    match (state.messages.get(ix), &state.reply) {
        (Some(message), _) => message_row(panel, ix, message, state.offers_retry(ix), cx),
        (None, Some(reply)) => reply_row(reply.clone(), state.reply_time.clone(), cx),
        (None, None) => div().into_any_element(),
    }
}

/// The speaker in the text colour, then the time apart from it in muted tabular figures.
fn speaker(role: Role, time: Option<SharedString>, cx: &App) -> MessageHeader {
    let (header, label) = match role {
        Role::User => (MessageHeader::new(), USER_LABEL),
        Role::Assistant => (
            MessageHeader::new().child(Icon::new(IconName::Bot).xsmall()),
            ASSISTANT_LABEL,
        ),
    };
    header
        .gap_1p5()
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().foreground)
                .child(label),
        )
        .when_some(time, |header, time| {
            header.child(
                div()
                    .font_weight(FontWeight::NORMAL)
                    .font_features(tabular_figures())
                    .child(time),
            )
        })
}

/// A state under a message that assistive technology reads as a status, named `label`.
fn status(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Stateful<Div> {
    h_flex()
        .id(id)
        .role(AxRole::Status)
        .aria_label(label)
        .min_w_0()
        .gap_1()
}

/// A message: yours as typed (line breaks kept) in a muted bubble on the trailing edge, the
/// assistant's as plain Markdown on the leading edge. Under a reply the user cut short,
/// "Stopped"; under one whose request failed, why, and Retry while it ends the transcript.
fn message_row(
    panel: &WeakEntity<ChatPanel>,
    ix: usize,
    message: &ChatMessage,
    retry: bool,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let written = !message.text.trim().is_empty();
    let (alignment, bubble) = match message.role {
        Role::User => (
            MessageAlignment::End,
            Bubble::new()
                .with_variant(BubbleVariant::Muted)
                .child(div().text_sm().child(message.text.clone())),
        ),
        Role::Assistant => (
            MessageAlignment::Start,
            Bubble::new().with_variant(BubbleVariant::Ghost).child(
                TextView::markdown(("chat-message", ix), message.text.clone())
                    .selectable(true)
                    .text_sm(),
            ),
        ),
    };
    // Without text there is no ghost bubble that would inset the header and footer: keep the
    // edge a reply's text starts at.
    let footer = MessageFooter::new().when(!written, |footer| footer.content_inset(false));
    let footer = match &message.error {
        Some(error) => Some(
            footer.items_start().child(
                status(("chat-failed", ix), error.clone())
                    .flex_1()
                    .items_start()
                    .child(
                        Icon::new(IconName::CircleAlert)
                            .xsmall()
                            .text_color(theme.danger),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .whitespace_normal()
                            .text_color(theme.foreground)
                            .child(error.clone()),
                    )
                    .when(retry, |row| {
                        let panel = panel.clone();
                        row.child(
                            Button::new(("chat-retry", ix))
                                .ghost()
                                .xsmall()
                                .icon(IconName::RefreshCw)
                                .label(RETRY)
                                .on_click(move |_, _, cx| {
                                    panel
                                        .update(cx, |_, cx| cx.emit(ChatPanelEvent::Retry))
                                        .ok();
                                }),
                        )
                    }),
            ),
        ),
        None if message.stopped => Some(
            footer.child(
                status(("chat-stopped", ix), STOPPED)
                    .child(Icon::new(IconName::Square).xsmall())
                    .child(STOPPED),
            ),
        ),
        None => None,
    };
    Message::new()
        .alignment(alignment)
        .header(
            speaker(message.role, message.time.clone(), cx)
                .when(!written, |header| header.content_inset(false)),
        )
        .when(written, |row| {
            row.content(MessageContent::new().bubble(bubble))
        })
        .when_some(footer, |row, footer| row.footer(footer))
        .into_any_element()
}

/// The reply in progress: its text so far, then a shimmering status that says the assistant is
/// still thinking (no text yet) or writing. The header and the status keep the reply's edge
/// while there is no text yet: a message without a ghost bubble would inset them.
fn reply_row(reply: SharedString, time: Option<SharedString>, cx: &App) -> AnyElement {
    let started = !reply.trim().is_empty();
    let (shown, spoken) = if started {
        (WRITING, WRITING_STATUS)
    } else {
        (THINKING, THINKING_STATUS)
    };
    Message::new()
        .header(speaker(Role::Assistant, time, cx).content_inset(false))
        .when(started, |row| {
            row.content(
                MessageContent::new().bubble(
                    Bubble::new().with_variant(BubbleVariant::Ghost).child(
                        TextView::markdown("chat-reply", reply)
                            .selectable(true)
                            .text_sm()
                            .stream_fade(true),
                    ),
                ),
            )
        })
        .footer(
            MessageFooter::new().content_inset(false).child(
                status("chat-reply-status", spoken).child(ShimmerText::new(shown).text_sm()),
            ),
        )
        .into_any_element()
}

impl ChatPanel {
    fn render_chips(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, warning) = (theme.muted_foreground, theme.warning);
        let chips = self.chips.iter().enumerate().map(|(index, chip)| {
            Tag::secondary().xsmall().child(
                h_flex()
                    .gap_1()
                    .child(chip.label.clone())
                    .children(
                        chip.warning
                            .clone()
                            .map(|warn| div().text_color(warning).child(warn)),
                    )
                    .child(
                        Button::new(("chat-chip-remove", index))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .tooltip("Remove from the context")
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(ChatPanelEvent::RemoveChip(index))
                            })),
                    ),
            )
        });
        h_flex()
            .flex_wrap()
            .gap_1()
            .items_center()
            .child(div().text_xs().text_color(muted).child("Context"))
            .children(chips)
            .child(
                Button::new("chat-add-context")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Plus)
                    .label("Add")
                    .tooltip("Add context")
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatPanelEvent::AddContext))),
            )
    }

    fn render_prompt_footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let blank = submission(&self.prompt.read(cx).value()).is_none();
        let muted = cx.theme().muted_foreground;
        let action = if self.reply.is_some() {
            Button::new("chat-stop")
                .xsmall()
                .danger()
                .icon(IconName::Square)
                .label("Stop")
                .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatPanelEvent::Stop)))
        } else {
            Button::new("chat-send")
                .xsmall()
                .primary()
                .icon(IconName::ArrowUp)
                .label("Send")
                .disabled(blank)
                .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)))
        };
        h_flex()
            .gap_2()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(muted)
                    .child(self.model_label.clone()),
            )
            .when(self.reply.is_some(), |row| {
                row.child(Spinner::new().xsmall().color(muted))
            })
            .child(action)
    }
}

impl Render for ChatPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (border, background) = (theme.border, theme.background);
        let empty = self.row_count() == 0;

        let header = h_flex()
            .flex_shrink_0()
            .justify_between()
            .px_3()
            .py_1p5()
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(ASSISTANT_LABEL),
            )
            .child(
                Button::new("chat-new-conversation")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Plus)
                    .tooltip("New conversation")
                    .disabled(empty)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatPanelEvent::NewConversation))),
            );

        let transcript = if empty {
            Empty::new()
                .header(
                    EmptyHeader::new()
                        .media(EmptyMedia::new().child(Icon::new(IconName::Bot).large()))
                        .title(EmptyTitle::new().child(EMPTY_TITLE))
                        .description(EmptyDescription::new().child(EMPTY_DESCRIPTION)),
                )
                .into_any_element()
        } else {
            let panel = cx.entity().downgrade();
            MessageScroller::new(
                "chat-transcript",
                self.scroller.clone(),
                move |ix, _, cx| transcript_row(&panel, ix, cx),
            )
            .with_row_style(StyleRefinement::default().pb_5())
            .with_bottom_fade(background)
            .into_any_element()
        };

        v_flex()
            .size_full()
            .bg(background)
            .child(header)
            .child(div().flex_1().min_h_0().flex().child(transcript))
            .child(
                v_flex()
                    .flex_shrink_0()
                    .gap_2()
                    .p_3()
                    .border_t_1()
                    .border_color(border)
                    .child(self.render_chips(cx))
                    .child(Textarea::new(&self.prompt).aria_label("Prompt"))
                    .child(self.render_prompt_footer(cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{ChatMessage, Role, submission};

    #[test]
    fn blank_prompts_are_not_submitted_and_text_is_trimmed() {
        assert_eq!(submission(""), None);
        assert_eq!(submission("  \n\t "), None);
        assert_eq!(
            submission("\n  hello\nworld  \n").as_deref(),
            Some("hello\nworld")
        );
    }

    #[test]
    fn a_message_starts_without_time_or_failure_and_keeps_the_time_it_is_given() {
        let message = ChatMessage::assistant("Hi");
        assert_eq!(message.role, Role::Assistant);
        assert_eq!(message.time, None);
        assert_eq!(message.error, None);
        assert!(!message.stopped);
        let message = ChatMessage::user("Hello").with_time("10:42");
        assert_eq!(message.role, Role::User);
        assert_eq!(message.time.as_deref(), Some("10:42"));
    }
}
