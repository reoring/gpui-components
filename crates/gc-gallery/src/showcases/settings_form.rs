//! Usage example of the `settings-form` template: six editor settings of four kinds, two of them
//! changed from their defaults (Vim mode on, font size 16), so those rows show their dot and reset
//! button and the header reads "2 modified". The page notes the last event, where a real
//! application would store the value.

use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::settings_form::{
    Setting, SettingKind, SettingValue, SettingsForm, SettingsFormEvent,
};

fn settings() -> Vec<Setting> {
    let setting = |id: &str, title: &str, description: &str, kind, default, value| Setting {
        id: SharedString::from(id.to_owned()),
        title: SharedString::from(title.to_owned()),
        description: SharedString::from(description.to_owned()),
        kind,
        default,
        value,
    };
    vec![
        setting(
            "vim-mode",
            "Vim mode",
            "Modal editing with Vim keys.",
            SettingKind::Switch,
            SettingValue::Bool(false),
            SettingValue::Bool(true),
        ),
        setting(
            "relative-numbers",
            "Relative line numbers",
            "Number the gutter from the cursor line.",
            SettingKind::Switch,
            SettingValue::Bool(false),
            SettingValue::Bool(false),
        ),
        setting(
            "font-size",
            "Font size",
            "Size of the editor text in pixels, 8 to 32.",
            SettingKind::Number {
                min: 8.,
                max: 32.,
                step: 1.,
            },
            SettingValue::Number(14.),
            SettingValue::Number(16.),
        ),
        setting(
            "word-wrap",
            "Word wrap",
            "Wrap long lines at the editor width.",
            SettingKind::Switch,
            SettingValue::Bool(true),
            SettingValue::Bool(true),
        ),
        setting(
            "theme",
            "Theme",
            "Colours of every window.",
            SettingKind::Choice(vec!["System".into(), "Light".into(), "Dark".into()]),
            SettingValue::Choice(0),
            SettingValue::Choice(0),
        ),
        setting(
            "display-name",
            "Display name",
            "Shown to collaborators; empty joins as Guest.",
            SettingKind::Text {
                placeholder: "Guest".into(),
            },
            SettingValue::Text(SharedString::default()),
            SettingValue::Text(SharedString::default()),
        ),
    ]
}

struct SettingsFormDemo {
    form: Entity<SettingsForm>,
    /// The last event, as a real application would store it.
    last: Option<SharedString>,
    _events: Subscription,
}

impl SettingsFormDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let form = cx.new(|cx| SettingsForm::new("Editor", settings(), window, cx));
        let _events = cx.subscribe(&form, |this, _, event: &SettingsFormEvent, cx| {
            let note = match event {
                SettingsFormEvent::Changed { id, value } => format!("Stored {id} = {value:?}."),
                SettingsFormEvent::Reset { id } => format!("Stored the default of {id}."),
                SettingsFormEvent::ResetAll => "Stored every default.".to_owned(),
            };
            this.last = Some(note.into());
            cx.notify();
        });
        Self {
            form,
            last: None,
            _events,
        }
    }
}

impl Render for SettingsFormDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = (self.last.clone())
            .unwrap_or_else(|| SharedString::from("Changes apply as you make them."));
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_3()
                .child(div().flex_1().min_h_0().child(self.form.clone()))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(status),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| SettingsFormDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "settings-form",
        title: "Settings form, two settings modified",
        subject: Subject::Template("settings-form"),
        size: (680, 560),
        source: include_str!("settings_form.rs"),
        build,
    }
}
