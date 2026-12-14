//! The `chat-panel` template before the first message: the empty state above the prompt, with
//! no context added yet. The demo answers the panel's events as the `chat-panel` example does.

use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::chat_panel::{ChatMessage, ChatPanel, ChatPanelEvent, ContextChip};

/// What Add puts in the context, the first one not there yet; a real application opens a picker.
const ADDABLE: [&str; 2] = ["Current note", "Selection"];

struct ChatPanelEmptyDemo {
    panel: Entity<ChatPanel>,
    chips: Vec<ContextChip>,
    _events: Subscription,
}

impl ChatPanelEmptyDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let panel = cx.new(|cx| ChatPanel::new("Ollama · llama3.1", window, cx));
        let _events = cx.subscribe(&panel, |this, panel, event: &ChatPanelEvent, cx| {
            panel.update(cx, |panel, cx| match event {
                // A real application sends the prompt and streams the reply into the panel.
                ChatPanelEvent::Submit(prompt) => {
                    panel.push_message(ChatMessage::user(prompt.clone()), cx);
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
            chips: Vec::new(),
            _events,
        }
    }
}

impl Render for ChatPanelEmptyDemo {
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
    cx.new(|cx| ChatPanelEmptyDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "chat-panel-empty",
        title: "Chat panel, empty",
        subject: Subject::Template("chat-panel"),
        size: (440, 760),
        source: include_str!("chat_panel_empty.rs"),
        build,
    }
}
