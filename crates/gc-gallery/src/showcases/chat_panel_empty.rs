//! The `chat-panel` template before the first message: the empty state above the prompt, with
//! no context added yet.

use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::chat_panel::{ChatMessage, ChatPanel, ChatPanelEvent};

struct ChatPanelEmptyDemo {
    panel: Entity<ChatPanel>,
    _events: Subscription,
}

impl ChatPanelEmptyDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let panel = cx.new(|cx| ChatPanel::new("Ollama · llama3.1", window, cx));
        let _events = cx.subscribe(&panel, |_, panel, event: &ChatPanelEvent, cx| {
            // A real application sends the prompt and streams the reply into the panel.
            if let ChatPanelEvent::Submit(prompt) = event {
                panel.update(cx, |panel, cx| {
                    panel.push_message(ChatMessage::user(prompt.clone()), cx);
                    panel.begin_reply(cx);
                });
            }
        });
        Self { panel, _events }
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
