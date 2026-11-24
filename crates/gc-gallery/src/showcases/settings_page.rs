//! Template: an application settings page. The Kit's `Settings` element draws the sidebar
//! navigation (search, pages, the selected page's sections) and the active page: its title and
//! titled sections of labelled rows (inputs, a dropdown, switches, a radio group). Below it a
//! footer reports unsaved changes and holds Cancel and Save.
//!
//! The values live in one `Preferences` struct owned by the view. Every field reads and writes
//! it through the view entity; Save keeps the edited values, Cancel restores the saved ones.

use gc_contract::ShowcaseKind;
use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::radio::RadioGroup;
use gc_showcase::gpui_kit::component::setting::{
    SettingField, SettingGroup, SettingItem, SettingPage, Settings,
};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, IconName, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div, px,
};
use gc_showcase::{Showcase, stage};

const LANGUAGES: [(&str, &str); 3] = [("en", "English"), ("es", "Español"), ("de", "Deutsch")];
const THEMES: [&str; 3] = ["Light", "Dark", "System"];
const PLANS: [(&str, &str); 3] = [("free", "Free"), ("pro", "Pro"), ("team", "Team")];

#[derive(Clone, PartialEq)]
struct Preferences {
    name: SharedString,
    email: SharedString,
    language: SharedString,
    digest: bool,
    mentions: bool,
    theme: usize,
    two_factor: bool,
    plan: SharedString,
}

struct SettingsPage {
    saved: Preferences,
    edited: Preferences,
}

impl SettingsPage {
    fn new() -> Self {
        let saved = Preferences {
            name: "Ada Lovelace".into(),
            email: "ada@example.com".into(),
            language: "en".into(),
            digest: true,
            mentions: false,
            theme: 2,
            two_factor: true,
            plan: "pro".into(),
        };
        Self {
            edited: saved.clone(),
            saved,
        }
    }
}

/// A field of `Preferences` as the Kit's settings fields take it: a getter and a setter on the
/// view entity. The setter re-renders the view.
fn bind<T: 'static>(
    page: &Entity<SettingsPage>,
    get: fn(&Preferences) -> T,
    set: fn(&mut Preferences, T),
) -> (impl Fn(&App) -> T + 'static, impl Fn(T, &mut App) + 'static) {
    let (reader, writer) = (page.clone(), page.clone());
    (
        move |cx: &App| get(&reader.read(cx).edited),
        move |value: T, cx: &mut App| {
            writer.update(cx, |page, cx| {
                set(&mut page.edited, value);
                cx.notify();
            })
        },
    )
}

fn options(pairs: &[(&str, &str)]) -> Vec<(SharedString, SharedString)> {
    pairs
        .iter()
        .map(|&(value, label)| (value.into(), label.into()))
        .collect()
}

fn account_page(page: &Entity<SettingsPage>) -> SettingPage {
    let (name, set_name) = bind(page, |p| p.name.clone(), |p, v| p.name = v);
    let (email, set_email) = bind(page, |p| p.email.clone(), |p, v| p.email = v);
    let (language, set_language) = bind(page, |p| p.language.clone(), |p, v| p.language = v);
    let (digest, set_digest) = bind(page, |p| p.digest, |p, v| p.digest = v);
    let (mentions, set_mentions) = bind(page, |p| p.mentions, |p, v| p.mentions = v);
    let (theme, set_theme) = bind(page, |p| p.theme, |p, v| p.theme = v);
    let set_theme = std::rc::Rc::new(set_theme);

    SettingPage::new("Account")
        .icon(IconName::CircleUser)
        .default_open(true)
        .group(
            SettingGroup::new()
                .title("Profile")
                .item(SettingItem::new(
                    "Display name",
                    SettingField::input(name, set_name),
                ))
                .item(SettingItem::new(
                    "Email",
                    SettingField::input(email, set_email),
                ))
                .item(SettingItem::new(
                    "Language",
                    SettingField::dropdown(options(&LANGUAGES), language, set_language),
                )),
        )
        .group(
            SettingGroup::new()
                .title("Notifications")
                .item(
                    SettingItem::new("Weekly digest", SettingField::switch(digest, set_digest))
                        .description("A summary of activity every Monday."),
                )
                .item(
                    SettingItem::new(
                        "Mentions only",
                        SettingField::switch(mentions, set_mentions),
                    )
                    .description("Notify me only when someone mentions me."),
                ),
        )
        .group(
            SettingGroup::new()
                .title("Appearance")
                .item(SettingItem::new(
                    "Theme",
                    SettingField::render(move |_, _, cx| {
                        let set_theme = set_theme.clone();
                        RadioGroup::horizontal("theme")
                            .children(THEMES)
                            .selected_index(Some(theme(cx)))
                            .on_click(move |ix, _, cx| set_theme(*ix, cx))
                    }),
                )),
        )
}

fn privacy_page(page: &Entity<SettingsPage>) -> SettingPage {
    let (two_factor, set_two_factor) = bind(page, |p| p.two_factor, |p, v| p.two_factor = v);
    SettingPage::new("Privacy").icon(IconName::Eye).group(
        SettingGroup::new().title("Sign-in").item(
            SettingItem::new(
                "Two-factor authentication",
                SettingField::switch(two_factor, set_two_factor),
            )
            .description("Ask for a code from your authenticator app."),
        ),
    )
}

fn workspace_page(page: &Entity<SettingsPage>) -> SettingPage {
    let (plan, set_plan) = bind(page, |p| p.plan.clone(), |p, v| p.plan = v);
    SettingPage::new("Workspace")
        .icon(IconName::Building2)
        .group(
            SettingGroup::new()
                .title("Subscription")
                .item(SettingItem::new(
                    "Plan",
                    SettingField::dropdown(options(&PLANS), plan, set_plan),
                )),
        )
}

impl Render for SettingsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = cx.entity();
        let theme = cx.theme();
        let dirty = self.edited != self.saved;

        let footer =
            h_flex()
                .justify_between()
                .px_4()
                .py_3()
                .border_t_1()
                .border_color(theme.border)
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(if dirty {
                            "You have unsaved changes"
                        } else {
                            "All changes saved"
                        }),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(Button::new("cancel").secondary().label("Cancel").on_click(
                            cx.listener(|this, _, _, cx| {
                                this.edited = this.saved.clone();
                                cx.notify();
                            }),
                        ))
                        .child(
                            Button::new("save")
                                .primary()
                                .label("Save")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.saved = this.edited.clone();
                                    cx.notify();
                                })),
                        ),
                );

        stage(cx).child(
            v_flex()
                .size_full()
                .border_1()
                .border_color(theme.border)
                .rounded(theme.radius_lg)
                .overflow_hidden()
                .child(div().flex_1().min_h_0().child(
                    Settings::new("settings").sidebar_width(px(220.)).pages([
                        account_page(&page),
                        privacy_page(&page),
                        workspace_page(&page),
                    ]),
                ))
                .child(footer),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| SettingsPage::new()).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "settings-page",
        title: "Settings page",
        kind: ShowcaseKind::Template,
        component: None,
        size: (960, 640),
        source: include_str!("settings_page.rs"),
        build,
    }
}
