//! Usage example of the `welcome-page` template: the first-run page of a notes application with
//! a section of setting rows (a segmented choice, a switch, a button) and the assistant's provider
//! as choice cards, one selected. The demo stands in for the application: it records the last
//! change the page emitted.

use gc_showcase::gpui_kit::component::{ActiveTheme as _, IconName};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, Focusable as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::welcome_page::{
    self, CardChoice, ChoiceCard, Control, SettingRow, Welcome, WelcomePage, WelcomePageEvent,
    WelcomeSection,
};

fn welcome() -> Welcome {
    Welcome {
        icon: IconName::BookOpen,
        title: "Welcome to Folio".into(),
        subtitle: "Markdown notes, linked and shared".into(),
        sections: vec![
            WelcomeSection {
                title: "Basics".into(),
                description: None,
                rows: vec![
                    SettingRow {
                        id: "theme".into(),
                        title: "Theme".into(),
                        description: "Follow the system, or keep one look.".into(),
                        control: Control::Segmented {
                            options: vec!["Light".into(), "Dark".into(), "System".into()],
                            selected: 2,
                        },
                    },
                    SettingRow {
                        id: "vim".into(),
                        title: "Vim mode".into(),
                        description: "Modal editing with normal, insert and visual modes.".into(),
                        control: Control::Switch(true),
                    },
                    SettingRow {
                        id: "import".into(),
                        title: "Import notes".into(),
                        description: "Bring a folder of Markdown files in.".into(),
                        control: Control::Button("Choose Folder…".into()),
                    },
                ],
                cards: None,
            },
            WelcomeSection {
                title: "AI Assistant".into(),
                description: Some(
                    "Ask about and edit your notes with a language model. Nothing is sent until \
                     you pick one."
                        .into(),
                ),
                rows: Vec::new(),
                cards: Some(CardChoice {
                    id: "provider".into(),
                    cards: vec![
                        ChoiceCard {
                            icon: IconName::Cpu,
                            title: "Ollama".into(),
                            description: "Runs on this computer".into(),
                        },
                        ChoiceCard {
                            icon: IconName::Globe,
                            title: "OpenAI-compatible".into(),
                            description: "Needs an API key".into(),
                        },
                        ChoiceCard {
                            icon: IconName::Bot,
                            title: "Anthropic".into(),
                            description: "Needs an API key".into(),
                        },
                    ],
                    selected: Some(0),
                    optional: true,
                }),
            },
        ],
        footer_note: "Everything here and more lives in Settings.".into(),
    }
}

struct WelcomePageDemo {
    page: Entity<WelcomePage>,
    /// What the page emitted last; a real application writes it to its config.
    last: Option<SharedString>,
    _events: Subscription,
}

impl WelcomePageDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let page = cx.new(|cx| WelcomePage::new(welcome(), cx));
        window.focus(&page.focus_handle(cx), cx);
        let _events = cx.subscribe(&page, |this, _, event: &WelcomePageEvent, cx| {
            this.last = Some(match event {
                WelcomePageEvent::Toggled { id, on } => format!("{id} = {on}").into(),
                WelcomePageEvent::Chose { id, index } => format!("{id} = #{index}").into(),
                WelcomePageEvent::Picked { id, card } => format!("{id} = {card:?}").into(),
                WelcomePageEvent::Pressed { id } => format!("{id} pressed").into(),
                WelcomePageEvent::Finished => "setup finished".into(),
            });
            cx.notify();
        });
        Self {
            page,
            last: None,
            _events,
        }
    }
}

impl Render for WelcomePageDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx)
            .child(
                div()
                    .size_full()
                    .border_1()
                    .border_color(theme.border)
                    .rounded(theme.radius_lg)
                    .overflow_hidden()
                    .child(self.page.clone()),
            )
            .children(self.last.clone().map(|last| {
                div()
                    .absolute()
                    .top_1()
                    .right_6()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(last)
            }))
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    welcome_page::bind_keys(cx);
    cx.new(|cx| WelcomePageDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "welcome-page",
        title: "Welcome page",
        subject: Subject::Template("welcome-page"),
        size: (900, 740),
        source: include_str!("welcome_page.rs"),
        build,
    }
}
