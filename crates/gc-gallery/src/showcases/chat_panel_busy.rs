//! The `chat-panel` template while a request is in flight: the reply streams in under the
//! question, its status says the assistant is writing, the prompt's Send has turned into Stop,
//! and Stop keeps the partial reply, marked. After Stop the demo answers the panel's other
//! events as the `chat-panel` example does.

use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::chat_panel::{ChatMessage, ChatPanel, ChatPanelEvent, ContextChip};

const QUESTION: &str = "Summarise what changed in the release notes.";
/// Fixed times, formatted as the application would; the demo reads no clock.
const ASKED_AT: &str = "09:58";
const NEXT_AT: &str = "10:01";
const PARTIAL_REPLY: &str = "Three changes stand out:\n\n\
1. **Faster start-up**: the index loads in the background.\n\
2. **Offline mode**: edits queue up and sync when you reconnect.\n\
3. ";

/// What Add puts in the context, the first one not there yet; a real application opens a picker.
const ADDABLE: [&str; 2] = ["CHANGELOG.md", "release-notes.md"];

struct ChatPanelBusyDemo {
    panel: Entity<ChatPanel>,
    chips: Vec<ContextChip>,
    _events: Subscription,
}

impl ChatPanelBusyDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let chips = vec![ContextChip {
            label: "CHANGELOG.md".into(),
            warning: None,
        }];
        let panel = cx.new(|cx| {
            let mut panel = ChatPanel::new("Anthropic · claude-sonnet", window, cx);
            panel.set_messages(vec![ChatMessage::user(QUESTION).with_time(ASKED_AT)], cx);
            panel.set_context(chips.clone(), cx);
            panel.begin_reply(cx);
            panel.set_reply_time(Some(ASKED_AT.into()), cx);
            panel.append_reply(PARTIAL_REPLY, cx);
            panel
        });
        let _events = cx.subscribe(&panel, |this, panel, event: &ChatPanelEvent, cx| {
            panel.update(cx, |panel, cx| match event {
                // A real application sends the prompt and streams the answer.
                ChatPanelEvent::Submit(prompt) => {
                    panel.push_message(ChatMessage::user(prompt.clone()).with_time(NEXT_AT), cx);
                    panel.begin_reply(cx);
                }
                // A real application cancels its request first.
                ChatPanelEvent::Stop => panel.end_reply(true, cx),
                // A real application asks again for the failed reply.
                ChatPanelEvent::Retry => panel.begin_reply(cx),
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

impl Render for ChatPanelBusyDemo {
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
    cx.new(|cx| ChatPanelBusyDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "chat-panel-busy",
        title: "Chat panel, reply in progress",
        subject: Subject::Template("chat-panel"),
        size: (440, 760),
        source: include_str!("chat_panel_busy.rs"),
        build,
    }
}
