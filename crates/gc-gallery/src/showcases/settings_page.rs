//! Usage example of the `settings-page` template: the page mounted with one user's preferences,
//! framed like a window region. The application stores what `SettingsPageEvent::Saved` carries.

use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::settings_page::{Preferences, SettingsPage, SettingsPageEvent};

struct SettingsPageDemo {
    page: Entity<SettingsPage>,
    /// Name of whoever saved last; a real application writes the preferences to its config.
    saved_by: Option<SharedString>,
    _saved: Subscription,
}

impl SettingsPageDemo {
    fn new(cx: &mut Context<Self>) -> Self {
        let page = cx.new(|_| {
            SettingsPage::new(Preferences {
                name: "Ada Lovelace".into(),
                email: "ada@example.com".into(),
                language: "en".into(),
                digest: true,
                mentions: false,
                theme: 2,
                two_factor: true,
                plan: "pro".into(),
            })
        });
        let _saved = cx.subscribe(
            &page,
            |this, _, event: &SettingsPageEvent, cx| match event {
                SettingsPageEvent::Saved(preferences) => {
                    this.saved_by = Some(preferences.name.clone());
                    cx.notify();
                }
                SettingsPageEvent::Cancelled => {}
            },
        );
        Self {
            page,
            saved_by: None,
            _saved,
        }
    }
}

impl Render for SettingsPageDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx)
            .child(
                div()
                    .size_full()
                    .border_1()
                    .border_color(theme.border)
                    .overflow_hidden()
                    .child(self.page.clone()),
            )
            .children(self.saved_by.clone().map(|name| {
                div()
                    .absolute()
                    .top_1()
                    .right_6()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(SharedString::from(format!("Stored preferences of {name}")))
            }))
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(SettingsPageDemo::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "settings-page",
        title: "Settings page",
        subject: Subject::Template("settings-page"),
        // Tall enough that the Account page, Theme included, shows without scrolling.
        size: (960, 720),
        source: include_str!("settings_page.rs"),
        build,
    }
}
