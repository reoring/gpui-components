//! Profile page: the account's avatar (initials), name and role over an editable details form —
//! name, email, job title, a time-zone select and a bio — that counts unsaved changes in a
//! footer with Cancel and Save, and a danger zone whose Delete account button only asks.
//!
//! The footer compares the saved [`Profile`] with the fields as typed ([`changes`]). Save, enabled
//! while something changed and [`problems`] finds nothing, stores the values [`trimmed`] and
//! emits [`ProfilePageEvent::Saved`]; Cancel puts the saved values back. Delete account only
//! emits [`ProfilePageEvent::DeleteAccount`]: the application confirms (`confirm-dialog`).
//!
//! # Use
//!
//! ```ignore
//! let page = cx.new(|cx| ProfilePage::new(profile, time_zones, window, cx));
//! cx.subscribe(&page, |this, _, event: &ProfilePageEvent, cx| match event {
//!     ProfilePageEvent::Saved(profile) => this.store(profile.clone(), cx),
//!     ProfilePageEvent::DeleteAccount => this.confirm_delete(cx),
//! })
//! .detach();
//! // In render, inside a parent with a definite size (a window, a settings pane):
//! div().size_full().child(page.clone())
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up.
//!
//! # Adapt
//!
//! - [`Profile`] and the rows of `render`'s form: one `Field` per value; `read` takes each value
//!   from its control and `set_fields` puts it back.
//! - [`problems`]: which values the page refuses to save.
//! - The danger zone's copy (`DANGER_*`), `COLUMN_WIDTH`.

use gpui_kit::component::avatar::Avatar;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::form::{Field, Form};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IndexPath, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, Div, Entity, EventEmitter, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div,
    px,
};

const COLUMN_WIDTH: f32 = 640.;
const BIO_ROWS: (usize, usize) = (3, 6);
const DANGER_TITLE: &str = "Delete account";
const DANGER_TEXT: &str =
    "Permanently remove your account and everything in it. This cannot be undone.";

type ZoneSelect = SelectState<SearchableVec<SharedString>>;

/// The values the page edits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    pub name: SharedString,
    pub email: SharedString,
    pub job_title: SharedString,
    /// One of the page's time zones.
    pub time_zone: SharedString,
    pub bio: SharedString,
}

pub enum ProfilePageEvent {
    /// Save: the edited profile, trimmed, which is now the saved one.
    Saved(Profile),
    /// Delete account was pressed; confirm before deleting anything.
    DeleteAccount,
}

/// What keeps a value from being saved, worded for the user; `None` where it is fine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Problems {
    pub name: Option<&'static str>,
    pub email: Option<&'static str>,
}

/// A name is required; an email address must look like one. Surrounding whitespace is ignored,
/// as Save removes it.
pub fn problems(profile: &Profile) -> Problems {
    Problems {
        name: profile.name.trim().is_empty().then_some("Enter your name."),
        email: (!is_email(profile.email.trim())).then_some("Enter a complete email address."),
    }
}

/// `profile` as Save stores it: every text value without surrounding whitespace.
pub fn trimmed(profile: &Profile) -> Profile {
    let trim = |text: &SharedString| SharedString::from(text.trim().to_owned());
    Profile {
        name: trim(&profile.name),
        email: trim(&profile.email),
        job_title: trim(&profile.job_title),
        time_zone: profile.time_zone.clone(),
        bio: trim(&profile.bio),
    }
}

/// Whether `text` looks like one email address: one `@` with text before it and a dotted domain
/// after it, without whitespace.
fn is_email(text: &str) -> bool {
    let Some((local, domain)) = text.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.contains('@')
        && !text.chars().any(char::is_whitespace)
        && domain.split_once('.').is_some_and(|(name, rest)| {
            !name.is_empty() && !rest.is_empty() && !rest.ends_with('.')
        })
}

/// How many values differ between `saved` and `edited`, compared exactly as typed, so a saved
/// value with surrounding whitespace does not count as a change.
pub fn changes(saved: &Profile, edited: &Profile) -> usize {
    [
        saved.name == edited.name,
        saved.email == edited.email,
        saved.job_title == edited.job_title,
        saved.time_zone == edited.time_zone,
        saved.bio == edited.bio,
    ]
    .into_iter()
    .filter(|same| !same)
    .count()
}

pub struct ProfilePage {
    saved: Profile,
    time_zones: Vec<SharedString>,
    name: Entity<InputState>,
    email: Entity<InputState>,
    job_title: Entity<InputState>,
    time_zone: Entity<ZoneSelect>,
    /// The select's choice; the select reports it only through its events.
    edited_zone: SharedString,
    bio: Entity<TextareaState>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ProfilePageEvent> for ProfilePage {}

impl ProfilePage {
    /// `time_zones` are the select's choices; `saved.time_zone` should be one of them.
    pub fn new(
        saved: Profile,
        time_zones: Vec<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = |value: &SharedString, window: &mut Window, cx: &mut Context<Self>| {
            let value = value.clone();
            cx.new(|cx| InputState::new(window, cx).default_value(value))
        };
        let (name, email, job_title) = (
            input(&saved.name, window, cx),
            input(&saved.email, window, cx),
            input(&saved.job_title, window, cx),
        );
        let bio = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(BIO_ROWS.0, BIO_ROWS.1)
                .default_value(saved.bio.clone())
        });
        let selected = time_zones.iter().position(|zone| *zone == saved.time_zone);
        let choices = SearchableVec::new(time_zones.clone());
        let time_zone = cx.new(|cx| {
            SelectState::new(choices, selected.map(IndexPath::new), window, cx).searchable(true)
        });
        let notify =
            |_: &mut Self, _: Entity<_>, _: &InputEvent, cx: &mut Context<Self>| cx.notify();
        let subscriptions = vec![
            cx.subscribe(&name, notify),
            cx.subscribe(&email, notify),
            cx.subscribe(&job_title, notify),
            cx.subscribe(&bio, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&time_zone, |this, _, event: &SelectEvent<_>, cx| {
                if let SelectEvent::Confirm(Some(zone)) = event {
                    this.edited_zone = zone.clone();
                    cx.notify();
                }
            }),
        ];
        Self {
            edited_zone: saved.time_zone.clone(),
            saved,
            time_zones,
            name,
            email,
            job_title,
            time_zone,
            bio,
            _subscriptions: subscriptions,
        }
    }

    /// The values in the fields, exactly as typed.
    fn read(&self, cx: &App) -> Profile {
        Profile {
            name: self.name.read(cx).value(),
            email: self.email.read(cx).value(),
            job_title: self.job_title.read(cx).value(),
            time_zone: self.edited_zone.clone(),
            bio: self.bio.read(cx).value(),
        }
    }

    /// Put `profile` in the fields without saving it: Cancel does so with the saved profile, an
    /// application with a draft it restores. The footer counts how the fields differ from the
    /// saved profile.
    pub fn set_fields(&mut self, profile: &Profile, window: &mut Window, cx: &mut Context<Self>) {
        for (input, value) in [
            (&self.name, &profile.name),
            (&self.email, &profile.email),
            (&self.job_title, &profile.job_title),
        ] {
            input.update(cx, |input, cx| input.set_value(value.clone(), window, cx));
        }
        self.bio
            .update(cx, |bio, cx| bio.set_value(profile.bio.clone(), window, cx));
        let index = self
            .time_zones
            .iter()
            .position(|zone| *zone == profile.time_zone);
        self.time_zone.update(cx, |select, cx| {
            select.set_selected_index(index.map(IndexPath::new), window, cx)
        });
        self.edited_zone = profile.time_zone.clone();
        cx.notify();
    }

    /// Store the fields, trimmed, and show the stored values.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let edited = self.read(cx);
        if changes(&self.saved, &edited) > 0 && problems(&edited) == Problems::default() {
            self.saved = trimmed(&edited);
            let saved = self.saved.clone();
            self.set_fields(&saved, window, cx);
            cx.emit(ProfilePageEvent::Saved(saved));
        }
    }
}

/// A titled section of the column.
fn section(title: &'static str) -> Div {
    v_flex().gap_3().child(
        div()
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .child(title),
    )
}

/// A labelled field with its problem, if any, under the control.
fn field(label: &'static str, control: impl IntoElement, problem: Option<&'static str>) -> Field {
    Field::new()
        .label(label)
        .child(control)
        .when_some(problem, |field, problem| {
            field.description_fn(move |_, cx| div().text_color(cx.theme().danger).child(problem))
        })
}

impl Render for ProfilePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let edited = self.read(cx);
        let changed = changes(&self.saved, &edited);
        let problems = problems(&edited);
        let blocked = changed == 0 || problems != Problems::default();
        let theme = cx.theme();

        let header = h_flex()
            .gap_4()
            .child(Avatar::new().name(edited.name.clone()).large())
            .child(
                v_flex()
                    .min_w_0()
                    .gap_0p5()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(edited.name.clone()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(edited.job_title.clone()),
                    ),
            );
        let details = section("Details").child(
            Form::new()
                .columns(2)
                .child(field("Name", Input::new(&self.name), problems.name))
                .child(field("Email", Input::new(&self.email), problems.email))
                .child(field("Job title", Input::new(&self.job_title), None))
                .child(field("Time zone", Select::new(&self.time_zone), None))
                .child(field("Bio", Textarea::new(&self.bio), None).col_span(2)),
        );
        let danger = section("Danger zone").child(
            h_flex()
                .gap_4()
                .p_4()
                .rounded(theme.radius_lg)
                .border_1()
                .border_color(theme.danger.opacity(0.5))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_0p5()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .child(DANGER_TITLE),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(DANGER_TEXT),
                        ),
                )
                .child(
                    Button::new("profile-delete")
                        .danger()
                        .label(DANGER_TITLE)
                        .on_click(
                            cx.listener(|_, _, _, cx| cx.emit(ProfilePageEvent::DeleteAccount)),
                        ),
                ),
        );
        let status = match changed {
            0 => "All changes saved".to_owned(),
            1 => "1 unsaved change".to_owned(),
            n => format!("{n} unsaved changes"),
        };
        let footer = h_flex()
            .flex_shrink_0()
            .justify_between()
            .px_4()
            .py_3()
            .border_t_1()
            .border_color(theme.border)
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(status),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("profile-cancel")
                            .label("Cancel")
                            .disabled(changed == 0)
                            .on_click(cx.listener(|this, _, window, cx| {
                                let saved = this.saved.clone();
                                this.set_fields(&saved, window, cx);
                            })),
                    )
                    .child(
                        Button::new("profile-save")
                            .primary()
                            .label("Save")
                            .disabled(blocked)
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                    ),
            );

        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                div()
                    .id("profile-body")
                    .flex_1()
                    .min_h_0()
                    .child(
                        v_flex().w_full().items_center().px_6().py_6().child(
                            v_flex()
                                .w_full()
                                .max_w(px(COLUMN_WIDTH))
                                .gap_6()
                                .child(header)
                                .child(details)
                                .child(danger),
                        ),
                    )
                    .overflow_y_scrollbar(),
            )
            .child(footer)
    }
}

#[cfg(test)]
mod tests {
    use super::{Problems, Profile, changes, problems, trimmed};

    fn ada() -> Profile {
        Profile {
            name: "Ada Lovelace".into(),
            email: "ada@example.com".into(),
            job_title: "Analyst".into(),
            time_zone: "Europe/London".into(),
            bio: "".into(),
        }
    }

    #[test]
    fn changes_compare_values_as_typed_and_save_trims_them() {
        let edited = Profile {
            job_title: "Mathematician".into(),
            bio: "Notes on the engine.".into(),
            ..ada()
        };
        assert_eq!(changes(&ada(), &edited), 2);
        // A saved bio ending in a newline, read back unchanged from its field: not a change.
        let saved = Profile {
            bio: "Notes on the engine.\n".into(),
            ..ada()
        };
        assert_eq!(changes(&saved, &saved.clone()), 0);
        assert_eq!(trimmed(&saved).bio.as_ref(), "Notes on the engine.");
        let padded = Profile {
            name: "  Ada Lovelace ".into(),
            email: " ada@example.com\n".into(),
            ..ada()
        };
        assert_eq!(changes(&ada(), &padded), 2);
        assert_eq!(problems(&padded), Problems::default());
        assert_eq!(trimmed(&padded), ada());
    }

    #[test]
    fn a_name_and_a_complete_email_are_required() {
        assert_eq!(problems(&ada()), Problems::default());
        let found = problems(&Profile {
            name: "   ".into(),
            email: "ada@example".into(),
            ..ada()
        });
        assert_eq!(found.name, Some("Enter your name."));
        assert_eq!(found.email, Some("Enter a complete email address."));
    }
}
