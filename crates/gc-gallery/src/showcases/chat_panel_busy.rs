//! The `chat-panel` template while a request is in flight: the reply streams in under the
//! question, the prompt's Send has turned into Stop, and Stop keeps the partial reply, marked.

use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::chat_panel::{ChatMessage, ChatPanel, ChatPanelEvent, ContextChip};

const QUESTION: &str = "Summarise what changed in the release notes.";
const PARTIAL_REPLY: &str = "Three changes stand out:\n\n\
1. **Faster start-up**: the index loads in the background.\n\
2. **Offline mode**: edits queue up and sync when you reconnect.\n\
3. ";

struct ChatPanelBusyDemo {
    panel: Entity<ChatPanel>,
    _events: Subscription,
}

impl ChatPanelBusyDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let panel = cx.new(|cx| {
            let mut panel = ChatPanel::new("Anthropic · claude-sonnet", window, cx);
            panel.set_messages(vec![ChatMessage::user(QUESTION)], cx);
            panel.set_context(
                vec![ContextChip {
                    label: "CHANGELOG.md".into(),
                    warning: None,
                }],
                cx,
            );
            panel.begin_reply(cx);
            panel.append_reply(PARTIAL_REPLY, cx);
            panel
        });
        let _events = cx.subscribe(&panel, |_, panel, event: &ChatPanelEvent, cx| {
            // A real application cancels its request first.
            if let ChatPanelEvent::Stop = event {
                panel.update(cx, |panel, cx| panel.end_reply(true, cx));
            }
        });
        Self { panel, _events }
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
