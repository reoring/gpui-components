//! Settings page: a sidebar of pages and the selected page's titled groups of labelled rows, above
//! a footer that reports unsaved changes and holds Cancel and Save.
//!
//! The Kit's `Settings` element draws the navigation (search, pages, the selected page's groups)
//! and the fields (inputs, dropdowns, switches, a radio group). The values live in one
//! [`Preferences`] struct owned by the view: every field reads and writes the edited copy, Save
//! emits it, Cancel restores the saved one and emits [`SettingsPageEvent::Cancelled`].
//!
//! # Use
//!
//! ```ignore
//! let page = cx.new(|_| SettingsPage::new(preferences));
//! cx.subscribe(&page, |this, _, event: &SettingsPageEvent, cx| match event {
//!     SettingsPageEvent::Saved(preferences) => this.store(preferences.clone(), cx),
//!     SettingsPageEvent::Cancelled => this.leave(cx),
//! })
//! .detach();
//! // In render, inside a parent with a definite size (a window, a dialog body, a column):
//! div().size_full().child(page.clone())
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up.
//!
//! # Adapt
//!
//! - [`Preferences`]: replace the fields with the application's settings.
//! - `account_page`, `privacy_page`, `workspace_page`: one function per sidebar page. A row is
//!   `SettingItem::new(label, SettingField::…(get, set))` with `get` and `set` from [`bind`].
//! - `LANGUAGES`, `THEMES`, `PLANS`: the choices of the dropdowns and the radio group.
//! - To apply every change at once instead of on Save, emit from [`bind`]'s setter and remove the
//!   footer.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::radio::RadioGroup;
use gpui_kit::component::setting::{
    SettingField, SettingGroup, SettingItem, SettingPage, Settings,
};
use gpui_kit::component::{ActiveTheme as _, IconName, h_flex, v_flex};
use gpui_kit::{
    App, Context, Entity, EventEmitter, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Window, div, px,
};

const SIDEBAR_WIDTH: f32 = 220.;
const LANGUAGES: [(&str, &str); 3] = [("en", "English"), ("es", "Español"), ("de", "Deutsch")];
const THEMES: [&str; 3] = ["Light", "Dark", "System"];
const PLANS: [(&str, &str); 3] = [("free", "Free"), ("pro", "Pro"), ("team", "Team")];

/// Every value the page edits.
#[derive(Clone, PartialEq)]
pub struct Preferences {
    pub name: SharedString,
    pub email: SharedString,
    /// A value of `LANGUAGES`.
    pub language: SharedString,
    pub digest: bool,
    pub mentions: bool,
    /// Index into `THEMES`.
    pub theme: usize,
    pub two_factor: bool,
    /// A value of `PLANS`.
    pub plan: SharedString,
}

pub enum SettingsPageEvent {
    /// Save was pressed; the preferences to store.
    Saved(Preferences),
    /// Cancel was pressed; the edits are undone.
    Cancelled,
}

pub struct SettingsPage {
    saved: Preferences,
    edited: Preferences,
}

impl EventEmitter<SettingsPageEvent> for SettingsPage {}

impl SettingsPage {
    pub fn new(saved: Preferences) -> Self {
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
                                cx.emit(SettingsPageEvent::Cancelled);
                                cx.notify();
                            }),
                        ))
                        .child(
                            Button::new("save")
                                .primary()
                                .label("Save")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.saved = this.edited.clone();
                                    cx.emit(SettingsPageEvent::Saved(this.saved.clone()));
                                    cx.notify();
                                })),
                        ),
                );

        v_flex()
            .size_full()
            .child(
                div().flex_1().min_h_0().child(
                    Settings::new("settings")
                        .sidebar_width(px(SIDEBAR_WIDTH))
                        .pages([
                            account_page(&page),
                            privacy_page(&page),
                            workspace_page(&page),
                        ]),
                ),
            )
            .child(footer)
    }
}
