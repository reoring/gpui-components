//! Profile page: the account's avatar (initials), name and role over an editable details form —
//! name, email, job title, a time-zone select and a bio — that counts unsaved changes in a
//! footer with Cancel and Save, and a danger zone whose Delete account button only asks.
//!
//! The footer compares the saved [`Profile`] with the fields as typed ([`changes`]). Save, enabled
//! while something changed and [`problems`] finds nothing, stores the values [`trimmed`] and
//! emits [`ProfilePageEvent::Saved`]; Cancel puts the saved values back. While either is disabled
//! its tooltip says why. Delete account only emits [`ProfilePageEvent::DeleteAccount`]: the
//! application confirms (`confirm-dialog`).
//!
//! Every field keeps one line under its control, so the form does not move as it is edited: what
//! keeps the value from being saved, else how it changed ([`change_note`]), else a hint. Name
//! and Email are marked required.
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
//! - [`Profile`] and the rows of `render`'s form: one `Field` per value with its hint (`HINT_*`);
//!   `read` takes each value from its control and `set_fields` puts it back.
//! - [`problems`]: which values the page refuses to save.
//! - The wording: [`change_note`], [`status`], `NOTHING_TO_SAVE`, `FIX_FIRST`, `NOTHING_TO_UNDO`,
//!   the danger zone's copy (`DANGER_*`); `COLUMN_WIDTH`, in rems.
//!
//! # Keys
//!
//! Tab moves through the fields, Delete account and the footer's buttons; disabled buttons are
//! skipped. The time-zone select opens with Enter or Space and filters as you type.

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
    IntoElement, ParentElement as _, Render, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, rems,
};

/// The width of the form column and of the footer's row, in rems.
const COLUMN_WIDTH: f32 = 40.;
const BIO_ROWS: (usize, usize) = (3, 6);
/// The longest saved value a change note quotes, in characters.
const NOTE_QUOTE: usize = 32;
const HINT_NAME: &str = "Shown on your work and in mentions.";
const HINT_EMAIL: &str = "Where sign-in links and notices go.";
const HINT_JOB_TITLE: &str = "Optional; shown under your name.";
const HINT_TIME_ZONE: &str = "Used for dates and reminders.";
const HINT_BIO: &str = "A few sentences for people who look you up.";
const UNNAMED: &str = "No name";
const NOTHING_TO_SAVE: &str = "Nothing to save: every value is as saved.";
const FIX_FIRST: &str = "Fix the marked fields to save.";
const NOTHING_TO_UNDO: &str = "Nothing to undo: every value is as saved.";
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

impl Problems {
    /// How many values cannot be saved as they are.
    pub fn count(&self) -> usize {
        [self.name, self.email].iter().flatten().count()
    }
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

/// What a field says about its change from `saved` to `edited`, compared as typed: `None` when
/// unchanged, the saved value in quotes when it is short and on one line, else that it changed.
pub fn change_note(saved: &str, edited: &str) -> Option<SharedString> {
    if saved == edited {
        return None;
    }
    Some(if saved.trim().is_empty() {
        "Changed; was empty".into()
    } else if saved.contains('\n') || saved.chars().count() > NOTE_QUOTE {
        "Changed".into()
    } else {
        format!("Changed from “{saved}”").into()
    })
}

/// The footer's report: how many values are unsaved and how many of them keep Save disabled.
pub fn status(changes: usize, problems: usize) -> SharedString {
    let changed = match changes {
        0 => return "All changes saved".into(),
        1 => "1 unsaved change".to_owned(),
        n => format!("{n} unsaved changes"),
    };
    match problems {
        0 => changed.into(),
        1 => format!("{changed} · 1 field to fix").into(),
        n => format!("{changed} · {n} fields to fix").into(),
    }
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

/// A titled section of the column; the title is a heading to assistive technology.
fn section(title: &'static str) -> Div {
    v_flex().gap_3().child(
        div()
            .id(title)
            .role(Role::Heading)
            .aria_level(2)
            .aria_label(title)
            .text_sm()
            .font_weight(FontWeight::SEMIBOLD)
            .child(title),
    )
}

/// What a field says under its control, in order of precedence.
enum Note {
    /// What keeps the value from being saved.
    Problem(&'static str),
    /// How the value differs from the saved one.
    Changed(SharedString),
    /// What the value is for.
    Hint(&'static str),
}

impl Note {
    fn new(
        hint: &'static str,
        problem: Option<&'static str>,
        change: Option<SharedString>,
    ) -> Self {
        match (problem, change) {
            (Some(problem), _) => Note::Problem(problem),
            (None, Some(change)) => Note::Changed(change),
            (None, None) => Note::Hint(hint),
        }
    }
}

/// A labelled field with one line under the control, so the form keeps its shape as notes come
/// and go: a problem in the danger colour, a change in the text colour, a hint muted. Each says
/// what it is in words too.
fn field(label: &'static str, control: impl IntoElement, note: Note) -> Field {
    Field::new()
        .label(label)
        .child(control)
        .description_fn(move |_, cx| {
            let theme = cx.theme();
            let (text, color): (SharedString, _) = match &note {
                Note::Problem(problem) => ((*problem).into(), theme.danger),
                Note::Changed(change) => (change.clone(), theme.foreground),
                Note::Hint(hint) => ((*hint).into(), theme.muted_foreground),
            };
            div().min_w_0().truncate().text_color(color).child(text)
        })
}

/// The footer's report of the page's state, read out when it changes.
fn status_line(text: SharedString, changed: bool, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    div()
        .id("profile-status")
        .role(Role::Status)
        .aria_label(text.clone())
        .min_w_0()
        .truncate()
        .text_sm()
        .text_color(if changed {
            theme.foreground
        } else {
            theme.muted_foreground
        })
        .child(text)
}

impl Render for ProfilePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let edited = self.read(cx);
        let saved = &self.saved;
        let changed = changes(saved, &edited);
        let problems = problems(&edited);
        let unfixed = problems.count();
        let blocked = changed == 0 || unfixed > 0;
        let status = status_line(status(changed, unfixed), changed > 0, cx);
        let theme = cx.theme();

        let name = edited.name.trim();
        let header = h_flex()
            .gap_4()
            .child(Avatar::new().name(edited.name.clone()).large())
            .child(
                v_flex()
                    .min_w_0()
                    .gap_0p5()
                    .child(if name.is_empty() {
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.muted_foreground)
                            .child(UNNAMED)
                    } else {
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(SharedString::from(name.to_owned()))
                    })
                    // Missing information takes no space.
                    .when(!edited.job_title.trim().is_empty(), |names| {
                        names.child(
                            div()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(edited.job_title.clone()),
                        )
                    }),
            );
        let note = |hint, problem, saved: &SharedString, edited: &SharedString| {
            Note::new(hint, problem, change_note(saved, edited))
        };
        let details = section("Details").child(
            Form::new()
                .columns(2)
                .child(
                    field(
                        "Name",
                        Input::new(&self.name),
                        note(HINT_NAME, problems.name, &saved.name, &edited.name),
                    )
                    .required(true),
                )
                .child(
                    field(
                        "Email",
                        Input::new(&self.email),
                        note(HINT_EMAIL, problems.email, &saved.email, &edited.email),
                    )
                    .required(true),
                )
                .child(field(
                    "Job title",
                    Input::new(&self.job_title),
                    note(HINT_JOB_TITLE, None, &saved.job_title, &edited.job_title),
                ))
                .child(field(
                    "Time zone",
                    Select::new(&self.time_zone),
                    note(HINT_TIME_ZONE, None, &saved.time_zone, &edited.time_zone),
                ))
                .child(
                    field(
                        "Bio",
                        Textarea::new(&self.bio),
                        note(HINT_BIO, None, &saved.bio, &edited.bio),
                    )
                    .col_span(2),
                ),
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
        let save_reason = if changed == 0 {
            NOTHING_TO_SAVE
        } else {
            FIX_FIRST
        };
        // The footer's row is as wide as the column above it, so Save sits under the form.
        let footer = h_flex()
            .flex_shrink_0()
            .justify_center()
            .px_6()
            .py_3()
            .bg(theme.background)
            .border_t_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .w_full()
                    .max_w(rems(COLUMN_WIDTH))
                    .justify_between()
                    .gap_4()
                    .child(status)
                    .child(
                        h_flex()
                            .flex_shrink_0()
                            .gap_2()
                            .child(
                                Button::new("profile-cancel")
                                    .label("Cancel")
                                    .disabled(changed == 0)
                                    .when(changed == 0, |cancel| cancel.tooltip(NOTHING_TO_UNDO))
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
                                    .when(blocked, |save| save.tooltip(save_reason))
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.save(window, cx)),
                                    ),
                            ),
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
                                .max_w(rems(COLUMN_WIDTH))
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
    use super::{Problems, Profile, change_note, changes, problems, status, trimmed};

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
        assert_eq!(found.count(), 2);
        assert_eq!(problems(&ada()).count(), 0);
    }

    #[test]
    fn a_change_note_quotes_short_saved_values_only() {
        assert_eq!(change_note("Analyst", "Analyst"), None);
        assert_eq!(
            change_note("Analyst", "Mathematician").as_deref(),
            Some("Changed from “Analyst”")
        );
        assert_eq!(
            change_note("", "Analyst").as_deref(),
            Some("Changed; was empty")
        );
        assert_eq!(change_note("Two\nlines", "One").as_deref(), Some("Changed"));
        let long = "Writes notes on the Analytical Engine.";
        assert_eq!(change_note(long, "").as_deref(), Some("Changed"));
    }

    #[test]
    fn the_status_counts_changes_and_what_blocks_saving() {
        assert_eq!(status(0, 1).as_ref(), "All changes saved");
        assert_eq!(status(1, 0).as_ref(), "1 unsaved change");
        assert_eq!(status(2, 1).as_ref(), "2 unsaved changes · 1 field to fix");
        assert_eq!(status(3, 2).as_ref(), "3 unsaved changes · 2 fields to fix");
    }
}
