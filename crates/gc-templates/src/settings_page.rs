//! Settings page: a sidebar of pages and the selected page's titled groups of labelled rows, above
//! a footer that counts unsaved changes and holds Cancel and Save.
//!
//! The Kit's `Settings` element draws the navigation (search, pages, the selected page's groups)
//! and the fields (inputs, dropdowns, switches, a radio group). The values live in one
//! [`Preferences`] struct owned by the view: every field reads and writes the edited copy, Save
//! emits it, Cancel restores the saved one and emits [`SettingsPageEvent::Cancelled`].
//!
//! Every row has a label and a description, so the rows line up and search finds them by either.
//! A page with a field that differs from the saved preferences says "Unsaved" by its title, beside
//! a Revert button that puts that page's saved values back and leaves the other pages' edits
//! alone. The footer counts the changed fields ([`changes`]); Save stays disabled, and says why,
//! while there is nothing to save.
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
//! - [`Preferences`] and [`changes`]: replace the fields with the application's settings.
//! - `account_page`, `privacy_page`, `workspace_page`: one function per sidebar page. A row is
//!   `SettingItem::new(label, SettingField::…(get, set))` with `get`, `set` and `revert` from
//!   [`bind`]; the page's `unsaved_mark` takes the page's title and `revert`s.
//! - `LANGUAGES`, `THEMES`, `PLANS`: the choices of the dropdowns and the radio group.
//! - The wording: `UNSAVED`, `REVERT`, `NOTHING_TO_SAVE`, [`status`]; `SIDEBAR_WIDTH`, in rems.
//! - To apply every change at once instead of on Save, emit from [`bind`]'s setter and remove the
//!   footer.
//!
//! # Keys
//!
//! Tab moves through the search field, the pages, the page's Revert button, the fields and the
//! footer's buttons; the Kit's controls take Enter and Space. A disabled Save is skipped.

use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::radio::RadioGroup;
use gpui_kit::component::setting::{
    SettingField, SettingGroup, SettingItem, SettingPage, Settings,
};
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Context, Div, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, rems,
};

/// The sidebar's width, in rems, so it follows the theme's type size.
const SIDEBAR_WIDTH: f32 = 13.75;
const LANGUAGES: [(&str, &str); 3] = [("en", "English"), ("es", "Español"), ("de", "Deutsch")];
const THEMES: [&str; 3] = ["Light", "Dark", "System"];
const PLANS: [(&str, &str); 3] = [("free", "Free"), ("pro", "Pro"), ("team", "Team")];
const UNSAVED: &str = "Unsaved";
const REVERT: &str = "Put this page's saved values back";
const NOTHING_TO_SAVE: &str = "Nothing to save: every value is as saved.";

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

/// How many values differ between `saved` and `edited`: the footer's count.
pub fn changes(saved: &Preferences, edited: &Preferences) -> usize {
    [
        saved.name == edited.name,
        saved.email == edited.email,
        saved.language == edited.language,
        saved.digest == edited.digest,
        saved.mentions == edited.mentions,
        saved.theme == edited.theme,
        saved.two_factor == edited.two_factor,
        saved.plan == edited.plan,
    ]
    .into_iter()
    .filter(|same| !same)
    .count()
}

/// The footer's report of `changes` unsaved values.
pub fn status(changes: usize) -> SharedString {
    match changes {
        0 => "All changes saved".into(),
        1 => "1 unsaved change".into(),
        n => format!("{n} unsaved changes").into(),
    }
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

/// Whether a field differs from the saved preferences, and how to put the saved value back.
struct Revert {
    unsaved: Rc<dyn Fn(&App) -> bool>,
    restore: Rc<dyn Fn(&mut App)>,
}

impl Revert {
    fn new<T: PartialEq + 'static>(
        page: &Entity<SettingsPage>,
        get: fn(&Preferences) -> T,
        set: fn(&mut Preferences, T),
    ) -> Self {
        let (reader, writer) = (page.clone(), page.clone());
        Self {
            unsaved: Rc::new(move |cx: &App| {
                let page = reader.read(cx);
                get(&page.saved) != get(&page.edited)
            }),
            restore: Rc::new(move |cx: &mut App| {
                writer.update(cx, |page, cx| {
                    set(&mut page.edited, get(&page.saved));
                    cx.notify();
                })
            }),
        }
    }
}

/// A field of `Preferences` as the Kit's settings fields take it: a getter and a setter on the
/// view entity, and the field's [`Revert`]. The setter re-renders the view.
fn bind<T: PartialEq + 'static>(
    page: &Entity<SettingsPage>,
    get: fn(&Preferences) -> T,
    set: fn(&mut Preferences, T),
) -> (
    impl Fn(&App) -> T + 'static,
    impl Fn(T, &mut App) + 'static,
    Revert,
) {
    let (reader, writer) = (page.clone(), page.clone());
    (
        move |cx: &App| get(&reader.read(cx).edited),
        move |value: T, cx: &mut App| {
            writer.update(cx, |page, cx| {
                set(&mut page.edited, value);
                cx.notify();
            })
        },
        Revert::new(page, get, set),
    )
}

/// The mark beside page `title` while any of its `fields` differs from the saved preferences: a
/// word, not only a colour, and a Revert button, named after the page, that puts only these
/// fields' saved values back.
fn unsaved_mark(
    title: &'static str,
    fields: Vec<Revert>,
) -> impl Fn(&mut Window, &mut App) -> Div + 'static {
    let fields = Rc::new(fields);
    move |_: &mut Window, cx: &mut App| {
        let read: &App = cx;
        let unsaved = fields.iter().any(|field| (field.unsaved)(read));
        let fields = fields.clone();
        h_flex().gap_1().when(unsaved, |mark| {
            mark.child(Tag::secondary().small().rounded_full().child(UNSAVED))
                .child(
                    Button::new(SharedString::from(format!("settings-revert-{title}")))
                        .ghost()
                        .xsmall()
                        .icon(IconName::Undo2)
                        .accessibility_label(SharedString::from(format!("Revert {title}")))
                        .tooltip(REVERT)
                        .on_click(move |_, _, cx| {
                            for field in fields.iter() {
                                (field.restore)(cx);
                            }
                        }),
                )
        })
    }
}

fn options(pairs: &[(&str, &str)]) -> Vec<(SharedString, SharedString)> {
    pairs
        .iter()
        .map(|&(value, label)| (value.into(), label.into()))
        .collect()
}

fn account_page(page: &Entity<SettingsPage>) -> SettingPage {
    let (name, set_name, name_revert) = bind(page, |p| p.name.clone(), |p, v| p.name = v);
    let (email, set_email, email_revert) = bind(page, |p| p.email.clone(), |p, v| p.email = v);
    let (language, set_language, language_revert) =
        bind(page, |p| p.language.clone(), |p, v| p.language = v);
    let (digest, set_digest, digest_revert) = bind(page, |p| p.digest, |p, v| p.digest = v);
    let (mentions, set_mentions, mentions_revert) =
        bind(page, |p| p.mentions, |p, v| p.mentions = v);
    let (theme, set_theme, theme_revert) = bind(page, |p| p.theme, |p, v| p.theme = v);
    let set_theme = Rc::new(set_theme);
    let mark = unsaved_mark(
        "Account",
        vec![
            name_revert,
            email_revert,
            language_revert,
            digest_revert,
            mentions_revert,
            theme_revert,
        ],
    );

    SettingPage::new("Account")
        .icon(IconName::CircleUser)
        .description("Who you are, what reaches you and how the app looks.")
        .title_suffix(mark)
        .default_open(true)
        .group(
            SettingGroup::new()
                .title("Profile")
                .item(
                    SettingItem::new("Display name", SettingField::input(name, set_name))
                        .description("Shown to the people you work with."),
                )
                .item(
                    SettingItem::new("Email", SettingField::input(email, set_email))
                        .description("Where sign-in links and notifications go."),
                )
                .item(
                    SettingItem::new(
                        "Language",
                        SettingField::dropdown(options(&LANGUAGES), language, set_language),
                    )
                    .description("Used for menus, dates and numbers."),
                ),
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
            SettingGroup::new().title("Appearance").item(
                SettingItem::new(
                    "Theme",
                    SettingField::render(move |options, _, cx| {
                        let set_theme = set_theme.clone();
                        RadioGroup::horizontal("theme")
                            .children(THEMES)
                            .selected_index(Some(theme(cx)))
                            .disabled(options.is_disabled())
                            .on_click(move |ix, _, cx| set_theme(*ix, cx))
                    }),
                )
                .description("System follows the computer's light or dark setting."),
            ),
        )
}

fn privacy_page(page: &Entity<SettingsPage>) -> SettingPage {
    let (two_factor, set_two_factor, two_factor_revert) =
        bind(page, |p| p.two_factor, |p, v| p.two_factor = v);
    SettingPage::new("Privacy")
        .icon(IconName::Eye)
        .description("How you prove it is you.")
        .title_suffix(unsaved_mark("Privacy", vec![two_factor_revert]))
        .group(
            SettingGroup::new().title("Sign-in").item(
                SettingItem::new(
                    "Two-factor authentication",
                    SettingField::switch(two_factor, set_two_factor),
                )
                .description("Ask for a code from your authenticator app.")
                .keywords(["2FA", "MFA"]),
            ),
        )
}

fn workspace_page(page: &Entity<SettingsPage>) -> SettingPage {
    let (plan, set_plan, plan_revert) = bind(page, |p| p.plan.clone(), |p, v| p.plan = v);
    SettingPage::new("Workspace")
        .icon(IconName::Building2)
        .description("What everyone in the workspace shares.")
        .title_suffix(unsaved_mark("Workspace", vec![plan_revert]))
        .group(
            SettingGroup::new().title("Subscription").item(
                SettingItem::new(
                    "Plan",
                    SettingField::dropdown(options(&PLANS), plan, set_plan),
                )
                .description("Applies to every member from the next billing date.")
                .keywords(["billing", "subscription"]),
            ),
        )
}

impl Render for SettingsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = cx.entity();
        let theme = cx.theme();
        let changed = changes(&self.saved, &self.edited);
        let status = status(changed);

        let footer =
            h_flex()
                .flex_shrink_0()
                .justify_between()
                .gap_4()
                .px_4()
                .py_3()
                .bg(theme.background)
                .border_t_1()
                .border_color(theme.border)
                .child(
                    div()
                        .id("settings-status")
                        .role(Role::Status)
                        .aria_label(status.clone())
                        .min_w_0()
                        .truncate()
                        .text_sm()
                        .text_color(if changed > 0 {
                            theme.foreground
                        } else {
                            theme.muted_foreground
                        })
                        .child(status),
                )
                .child(
                    h_flex()
                        .flex_shrink_0()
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
                                .disabled(changed == 0)
                                .when(changed == 0, |save| save.tooltip(NOTHING_TO_SAVE))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.saved = this.edited.clone();
                                    cx.emit(SettingsPageEvent::Saved(this.saved.clone()));
                                    cx.notify();
                                })),
                        ),
                );

        let sidebar = rems(SIDEBAR_WIDTH).to_pixels(window.rem_size());
        v_flex()
            .size_full()
            .child(div().flex_1().min_h_0().child(
                Settings::new("settings").sidebar_width(sidebar).pages([
                    account_page(&page),
                    privacy_page(&page),
                    workspace_page(&page),
                ]),
            ))
            .child(footer)
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the glob would bring in GPUI's `test` attribute in place of the built-in one.
    use super::{Preferences, changes, status};

    fn ada() -> Preferences {
        Preferences {
            name: "Ada Lovelace".into(),
            email: "ada@example.com".into(),
            language: "en".into(),
            digest: true,
            mentions: false,
            theme: 2,
            two_factor: true,
            plan: "pro".into(),
        }
    }

    #[test]
    fn changes_count_every_field_that_differs_from_the_saved_one() {
        assert_eq!(changes(&ada(), &ada()), 0);
        let edited = Preferences {
            name: "Grace Hopper".into(),
            theme: 1,
            two_factor: false,
            ..ada()
        };
        assert_eq!(changes(&ada(), &edited), 3);
    }

    #[test]
    fn the_status_counts_unsaved_changes_in_words() {
        assert_eq!(status(0).as_ref(), "All changes saved");
        assert_eq!(status(1).as_ref(), "1 unsaved change");
        assert_eq!(status(4).as_ref(), "4 unsaved changes");
    }
}
