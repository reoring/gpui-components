//! A Kit `Form` of labelled `Field`s in two columns: required fields marked by the form, a
//! description under each control, and error text the view computes on every edit (the email
//! is checked, the bio is counted). The email starts invalid, so the first frame shows the
//! error state; Save is enabled only while the form is valid and reports when it ran.

use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::form::{Field, Form};
use gc_showcase::gpui_kit::component::input::{
    Input, InputEvent, InputGroup, InputState, Textarea, TextareaState,
};
use gc_showcase::gpui_kit::component::switch::Switch;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Disableable as _, h_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, Hsla, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const BIO_LIMIT: usize = 80;

struct FormFields {
    name: Entity<InputState>,
    email: Entity<InputState>,
    bio: Entity<TextareaState>,
    mentions: bool,
    saved: bool,
}

impl FormFields {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).default_value("Ada Lovelace"));
        let email = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("name@example.com")
                .default_value("ada@")
        });
        let bio = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 3)
                .default_value("Writes the first programs for the Analytical Engine.")
        });
        // Any edit revalidates and clears the "Saved" note.
        let edited = |this: &mut Self, cx: &mut Context<Self>| {
            this.saved = false;
            cx.notify();
        };
        cx.subscribe(&name, move |this, _, _: &InputEvent, cx| edited(this, cx))
            .detach();
        cx.subscribe(&email, move |this, _, _: &InputEvent, cx| edited(this, cx))
            .detach();
        cx.subscribe(&bio, move |this, _, _: &InputEvent, cx| edited(this, cx))
            .detach();
        Self {
            name,
            email,
            bio,
            mentions: true,
            saved: false,
        }
    }
}

/// What is wrong with an email address, if anything.
fn email_error(text: &str) -> Option<&'static str> {
    match text.split_once('@') {
        _ if text.is_empty() => Some("Email is required"),
        Some((name, domain)) if !name.is_empty() && domain.contains('.') => None,
        _ => Some("Enter a full address, like ada@example.com"),
    }
}

/// A field description: `error` in the danger colour when there is one, otherwise `help`.
fn note(field: Field, error: Option<SharedString>, help: &'static str, danger: Hsla) -> Field {
    match error {
        Some(error) => {
            field.description_fn(move |_, _| div().text_color(danger).child(error.clone()))
        }
        None => field.description(help),
    }
}

impl Render for FormFields {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (muted, danger) = (theme.muted_foreground, theme.danger);
        let name_error = self
            .name
            .read(cx)
            .value()
            .trim()
            .is_empty()
            .then(|| SharedString::from("Name is required"));
        let email_error = email_error(&self.email.read(cx).value()).map(SharedString::from);
        let bio_len = self.bio.read(cx).value().chars().count();
        let bio_error = (bio_len > BIO_LIMIT)
            .then(|| SharedString::from(format!("{bio_len} / {BIO_LIMIT}: too long")));
        let valid = name_error.is_none() && email_error.is_none() && bio_error.is_none();
        let status = match (valid, self.saved) {
            (_, true) => "Saved",
            (true, false) => "Ready to save",
            (false, false) => "Fix the fields marked in red",
        };

        let form = Form::vertical()
            .columns(2)
            .child(note(
                Field::new()
                    .label("Name")
                    .required(true)
                    .child(Input::new(&self.name).aria_label("Name")),
                name_error,
                "Shown on your profile",
                danger,
            ))
            .child(note(
                Field::new().label("Email").required(true).child(
                    InputGroup::new("email")
                        .invalid(email_error.is_some())
                        .input(Input::new(&self.email).aria_label("Email")),
                ),
                email_error,
                "Used for sign-in only",
                danger,
            ))
            .child(note(
                Field::new()
                    .label("Bio")
                    .col_span(2)
                    .child(Textarea::new(&self.bio).aria_label("Bio")),
                bio_error,
                "Up to 80 characters",
                danger,
            ))
            .child(
                Field::new()
                    .label("Notifications")
                    .col_span(2)
                    .description("Mentions in comments and reviews")
                    .child(
                        Switch::new("mentions")
                            .label("Email me when I am mentioned")
                            .checked(self.mentions)
                            .on_click(cx.listener(|this, on: &bool, _, cx| {
                                this.mentions = *on;
                                this.saved = false;
                                cx.notify();
                            })),
                    ),
            )
            .footer(
                h_flex()
                    .w_full()
                    .gap_3()
                    .child(div().flex_1().text_sm().text_color(muted).child(status))
                    .child(
                        Button::new("save")
                            .primary()
                            .label("Save")
                            .disabled(!valid)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.saved = true;
                                cx.notify();
                            })),
                    ),
            );

        stage(cx).child(form)
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| FormFields::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "form-fields",
        title: "Form fields",
        subject: Subject::Component("Form"),
        size: (560, 384),
        source: include_str!("form_fields.rs"),
        build,
    }
}
