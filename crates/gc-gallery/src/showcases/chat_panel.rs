//! Usage example of the `chat-panel` template: a short, idle conversation with Markdown in a
//! reply, a time beside each speaker and two context chips, framed like a dock panel. The last
//! reply failed part way: what came stays, the reason is under it, and Retry asks again. The
//! demo stands in for the application: it answers the panel's events by updating the
//! conversation from fixed text, and never calls a model or reads a clock.

use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::chat_panel::{ChatMessage, ChatPanel, ChatPanelEvent, ContextChip};

const QUESTION: &str = "How do I keep a view in sync with its model?";
const ANSWER: &str = "Observe the model and **notify** when it changes:\n\n\
```rust\n\
cx.observe(&model, |_, _, cx| cx.notify())\n    .detach();\n\
```\n\n\
Keep the `Subscription` instead of detaching it to stop listening early.";
const FOLLOW_UP: &str = "And for a list that keeps growing?";
const FOLLOW_UP_ANSWER: &str =
    "Use a virtual list and append rows as they arrive: it lays out only the rows on screen.";
const EXAMPLE: &str = "Can you show that as code?";
/// What came of the failed reply before the connection dropped.
const EXAMPLE_PARTIAL: &str = "Keep the rows in the model and";
const EXAMPLE_FAILED: &str = "The connection to Ollama was lost. The reply is incomplete.";
/// What Retry streams in place of the failed reply.
const EXAMPLE_ANSWER: &str = "Keep the rows in the model and tell the list how many arrived:\n\n\
```rust\n\
state.append(new_rows, cx);\n\
```";
/// When the person asked and when the retried reply came, as the application formats times.
const EXAMPLE_AT: &str = "10:46";
const RETRIED_AT: &str = "10:48";
/// The time a prompt sent in the demo carries.
const NEXT_AT: &str = "10:50";

/// What Add puts in the context, the first one not there yet; a real application opens a picker.
const ADDABLE: [&str; 3] = ["views.md", "models.md", "Open tabs"];

struct ChatPanelDemo {
    panel: Entity<ChatPanel>,
    chips: Vec<ContextChip>,
    _events: Subscription,
}

impl ChatPanelDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let chips = vec![
            ContextChip {
                label: "views.md".into(),
                warning: None,
            },
            ContextChip {
                label: "Selection".into(),
                warning: Some("truncated".into()),
            },
        ];
        let panel = cx.new(|cx| {
            let mut panel = ChatPanel::new("Ollama · llama3.1", window, cx);
            panel.set_messages(
                vec![
                    ChatMessage::user(QUESTION).with_time("10:41"),
                    ChatMessage::assistant(ANSWER).with_time("10:41"),
                    ChatMessage::user(FOLLOW_UP).with_time("10:44"),
                    ChatMessage::assistant(FOLLOW_UP_ANSWER).with_time("10:44"),
                    ChatMessage::user(EXAMPLE).with_time(EXAMPLE_AT),
                ],
                cx,
            );
            panel.begin_reply(cx);
            panel.set_reply_time(Some(EXAMPLE_AT.into()), cx);
            panel.append_reply(EXAMPLE_PARTIAL, cx);
            panel.fail_reply(EXAMPLE_FAILED, cx);
            panel.set_context(chips.clone(), cx);
            panel
        });
        let _events = cx.subscribe(&panel, |this, panel, event: &ChatPanelEvent, cx| {
            panel.update(cx, |panel, cx| match event {
                // A real application sends the prompt and streams the answer with
                // `append_reply`, then calls `end_reply(false)`.
                ChatPanelEvent::Submit(prompt) => {
                    panel.push_message(ChatMessage::user(prompt.clone()).with_time(NEXT_AT), cx);
                    panel.begin_reply(cx);
                }
                ChatPanelEvent::Stop => panel.end_reply(true, cx),
                // A real application asks again; here the failed reply is replaced by the
                // answer, streamed at once.
                ChatPanelEvent::Retry => {
                    let mut messages = panel.messages().to_vec();
                    messages.pop();
                    panel.set_messages(messages, cx);
                    panel.begin_reply(cx);
                    panel.set_reply_time(Some(RETRIED_AT.into()), cx);
                    panel.append_reply(EXAMPLE_ANSWER, cx);
                    panel.end_reply(false, cx);
                }
                ChatPanelEvent::RemoveChip(index) => {
                    this.chips.remove(*index);
                    panel.set_context(this.chips.clone(), cx);
                }
                ChatPanelEvent::AddContext => {
                    let missing = ADDABLE
                        .iter()
                        .find(|label| this.chips.iter().all(|chip| chip.label != **label));
                    if let Some(label) = missing {
                        this.chips.push(ContextChip {
                            label: (*label).into(),
                            warning: None,
                        });
                        panel.set_context(this.chips.clone(), cx);
                    }
                }
                // A real application cancels a request in flight first.
                ChatPanelEvent::NewConversation => {
                    panel.end_reply(true, cx);
                    panel.set_messages(Vec::new(), cx);
                }
            })
        });
        Self {
            panel,
            chips,
            _events,
        }
    }
}

impl Render for ChatPanelDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx).child(
            div()
                .size_full()
                .border_1()
                .border_color(theme.border)
                .rounded(theme.radius_lg)
                .overflow_hidden()
                .child(self.panel.clone()),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| ChatPanelDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "chat-panel",
        title: "Chat panel",
        subject: Subject::Template("chat-panel"),
        size: (440, 760),
        source: include_str!("chat_panel.rs"),
        build,
    }
}
