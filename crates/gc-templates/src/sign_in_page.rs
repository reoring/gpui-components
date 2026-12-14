//! Sign-in page: a centred card with the product mark and a title, email and password fields
//! that explain what is wrong with them, "Remember me", a Sign in button that turns busy, provider
//! buttons (GitHub, single sign-on) and links to reset the password or create an account.
//!
//! The page never authenticates. Sign in checks the fields with [`problems`]; when they pass it
//! emits [`SignInPageEvent::Submitted`] and stays busy (controls disabled, a spinner) until the
//! application calls [`SignInPage::refuse`] (the reason above the fields, the text kept) or
//! [`SignInPage::set_busy`]. A field shows its problem once it lost the focus with text in it,
//! was filled, or a sign-in was attempted. Editing a field hides a refusal.
//!
//! The three outcomes read apart without relying on colour: a field's problem is an alert with
//! a warning icon under that field; a refusal is an alert above the fields; while signing in,
//! the button says "Signing in…" with a spinner and the other controls are disabled. The card
//! narrows with its parent down to any width, its rows wrap instead of clipping, and the page
//! scrolls when it is shorter than the card, so Sign in is always reachable.
//!
//! # Use
//!
//! ```ignore
//! let page = cx.new(|cx| SignInPage::new(sign_in, window, cx)); // a `SignIn` of plain data
//! page.update(cx, |page, cx| page.fill(saved_email, "", window, cx)); // optional
//! cx.subscribe_in(&page, window, |this, page, event: &SignInPageEvent, window, cx| match event {
//!     SignInPageEvent::Submitted { email, password, remember } => {
//!         this.authenticate(email, password, *remember, cx); // later, on failure:
//!         // page.update(cx, |page, cx| page.refuse("Incorrect email or password.", cx));
//!     }
//!     SignInPageEvent::ProviderChosen(id) => this.start_oauth(id, window, cx),
//!     SignInPageEvent::ForgotPassword => this.show_reset(cx),
//!     SignInPageEvent::CreateAccount => this.show_sign_up(cx),
//! })
//! .detach();
//! // The page is the window's root view, or fills a parent with a definite size.
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up. Icons are `gpui_kit::assets::IconName`s; outside the Kit's default set they need
//! `gpui_kit::assets::AllAssets` or an `AssetSource` that adds them.
//!
//! # Adapt
//!
//! - [`SignIn`]: the mark, the copy and the providers; an empty provider list leaves out the
//!   divider and the buttons.
//! - [`problems`]: what the page refuses to send. Keep it lenient: the server decides whether a
//!   password is right, the page only catches what cannot be.
//! - The `const` strings: the page's wording; `CARD_WIDTH`, `MARK_SIZE`,
//!   `PROVIDER_MIN_WIDTH`.
//!
//! # Keys
//!
//! Tab moves through the fields, the checkbox, the link and the buttons. Enter in the email field
//! moves to the password; Enter in the password signs in. In a browser the GPUI web platform
//! delivers Enter twice: the second one finds the page busy and does nothing.

use gpui_kit::assets::IconName;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::form::{Field, Form};
use gpui_kit::component::input::{Input, InputContentType, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::separator::Separator;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AppContext as _, Context, Entity, EventEmitter, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, px,
};

/// The widest the card gets; a narrower parent narrows it.
const CARD_WIDTH: f32 = 380.;
const MARK_SIZE: f32 = 40.;
/// The narrowest a provider button gets before the next one wraps under it.
const PROVIDER_MIN_WIDTH: f32 = 140.;
const EMAIL_LABEL: &str = "Email";
const PASSWORD_LABEL: &str = "Password";
const EMAIL_PLACEHOLDER: &str = "name@example.com";
const PASSWORD_PLACEHOLDER: &str = "Your password";
const REMEMBER: &str = "Remember me";
const FORGOT: &str = "Forgot password?";
const SUBMIT: &str = "Sign in";
/// The Sign in button's label while the application answers.
const SIGNING_IN: &str = "Signing in…";
const DIVIDER: &str = "or continue with";
const NO_ACCOUNT: &str = "No account yet?";
const CREATE: &str = "Create account";

/// Everything the page shows besides what is typed.
#[derive(Clone)]
pub struct SignIn {
    /// The product mark: an icon in a primary tile, beside `product`.
    pub icon: IconName,
    pub product: SharedString,
    pub title: SharedString,
    pub subtitle: SharedString,
    /// Whether "Remember me" starts checked.
    pub remember: bool,
    pub providers: Vec<Provider>,
}

/// A sign-in provider button; a click emits [`SignInPageEvent::ProviderChosen`] with `id`.
#[derive(Clone)]
pub struct Provider {
    pub id: SharedString,
    pub label: SharedString,
    pub icon: IconName,
}

pub enum SignInPageEvent {
    /// Sign in with fields that pass [`problems`]: the trimmed email and the password as typed.
    /// The page is busy until [`SignInPage::refuse`] or [`SignInPage::set_busy`].
    Submitted {
        email: SharedString,
        password: SharedString,
        remember: bool,
    },
    ProviderChosen(SharedString),
    ForgotPassword,
    CreateAccount,
}

/// What keeps each field from being sent, worded for the user; `None` where the field is fine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Problems {
    pub email: Option<&'static str>,
    pub password: Option<&'static str>,
}

/// Check the fields before sending them: an email address is required and must look like one;
/// a password is required. Nothing else, so no account is locked out by the page's rules.
pub fn problems(email: &str, password: &str) -> Problems {
    let email = email.trim();
    Problems {
        email: if email.is_empty() {
            Some("Enter your email address.")
        } else if !is_email(email) {
            Some("Enter a complete email address.")
        } else {
            None
        },
        password: password.is_empty().then_some("Enter your password."),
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

pub struct SignInPage {
    sign_in: SignIn,
    email: Entity<InputState>,
    password: Entity<InputState>,
    remember: bool,
    /// Whether each field shows its problem (see the module documentation).
    show_email: bool,
    show_password: bool,
    busy: bool,
    refusal: Option<SharedString>,
    _input_events: [Subscription; 2],
}

impl EventEmitter<SignInPageEvent> for SignInPage {}

impl SignInPage {
    pub fn new(sign_in: SignIn, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let email = cx.new(|cx| InputState::new(window, cx).placeholder(EMAIL_PLACEHOLDER));
        let password = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(PASSWORD_PLACEHOLDER)
        });
        let _input_events = [
            cx.subscribe_in(&email, window, Self::on_input),
            cx.subscribe_in(&password, window, Self::on_input),
        ];
        Self {
            remember: sign_in.remember,
            sign_in,
            email,
            password,
            show_email: false,
            show_password: false,
            busy: false,
            refusal: None,
            _input_events,
        }
    }

    /// Put text in the fields: a remembered email, or what a password manager supplies. Filled
    /// fields that are not empty show their problems at once.
    pub fn fill(
        &mut self,
        email: impl Into<SharedString>,
        password: impl Into<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (email, password) = (email.into(), password.into());
        self.show_email = !email.is_empty();
        self.show_password = !password.is_empty();
        self.email
            .update(cx, |input, cx| input.set_value(email, window, cx));
        self.password
            .update(cx, |input, cx| input.set_value(password, window, cx));
        self.refusal = None;
        cx.notify();
    }

    /// The application refused the credentials: end the busy state and show `message` above the
    /// fields, which keep their text.
    pub fn refuse(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.busy = false;
        self.refusal = Some(message.into());
        cx.notify();
    }

    /// Turn the busy state on or off without a message, e.g. when a sign-in is cancelled.
    pub fn set_busy(&mut self, busy: bool, cx: &mut Context<Self>) {
        self.busy = busy;
        cx.notify();
    }

    fn on_input(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_email = *input == self.email;
        match event {
            InputEvent::PressEnter { .. } if is_email => self
                .password
                .update(cx, |password, cx| password.focus(window, cx)),
            InputEvent::PressEnter { .. } => self.submit(window, cx),
            InputEvent::Blur if !input.read(cx).value().is_empty() => match is_email {
                true => self.show_email = true,
                false => self.show_password = true,
            },
            InputEvent::Change => self.refusal = None,
            _ => {}
        }
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let email = self.email.read(cx).value().trim().to_owned();
        let password = self.password.read(cx).value();
        let problems = problems(&email, &password);
        (self.show_email, self.show_password) = (true, true);
        let first_wrong =
            (problems.email.map(|_| &self.email)).or(problems.password.map(|_| &self.password));
        if let Some(input) = first_wrong {
            input.update(cx, |input, cx| input.focus(window, cx));
        } else {
            self.busy = true;
            self.refusal = None;
            cx.emit(SignInPageEvent::Submitted {
                email: email.into(),
                password,
                remember: self.remember,
            });
        }
        cx.notify();
    }
}

/// A labelled field with its problem, if it shows one, under the control: an alert with a
/// warning icon, named by the problem so a screen reader announces it.
fn field(
    id: &'static str,
    label: &'static str,
    control: Input,
    problem: Option<&'static str>,
) -> Field {
    Field::new()
        .label(label)
        .child(control.aria_label(label))
        .when_some(problem, |field, problem| {
            field.description_fn(move |_, cx| {
                h_flex()
                    .id(id)
                    .role(Role::Alert)
                    .aria_label(problem)
                    .items_start()
                    .gap_1()
                    .text_color(cx.theme().danger)
                    .child(Icon::new(IconName::CircleAlert).xsmall().mt_0p5())
                    .child(problem)
            })
        })
}

impl Render for SignInPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let busy = self.busy;
        let problems = problems(
            &self.email.read(cx).value(),
            &self.password.read(cx).value(),
        );
        let sign_in = &self.sign_in;

        let mark = h_flex()
            .gap_2()
            .child(
                h_flex()
                    .size(px(MARK_SIZE))
                    .justify_center()
                    .rounded(theme.radius_lg)
                    .bg(theme.primary)
                    .text_color(theme.primary_foreground)
                    .child(Icon::new(sign_in.icon)),
            )
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(sign_in.product.clone()),
            );
        let heading = v_flex()
            .items_center()
            .gap_1()
            .text_center()
            .child(
                div()
                    .id("sign-in-title")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(sign_in.title.clone())
                    .text_xl()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(sign_in.title.clone()),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(sign_in.subtitle.clone()),
            );

        let form = Form::new()
            .child(field(
                "sign-in-email-problem",
                EMAIL_LABEL,
                Input::new(&self.email)
                    .content_type(InputContentType::EmailAddress)
                    .disabled(busy),
                problems.email.filter(|_| self.show_email),
            ))
            .child(field(
                "sign-in-password-problem",
                PASSWORD_LABEL,
                Input::new(&self.password)
                    .content_type(InputContentType::Password)
                    .mask_toggle()
                    .disabled(busy),
                problems.password.filter(|_| self.show_password),
            ));
        // Remember me and the reset link share a line while both fit, and wrap otherwise.
        let options = h_flex()
            .flex_wrap()
            .justify_between()
            .gap_x_4()
            .gap_y_2()
            .text_sm()
            .child(
                Checkbox::new("sign-in-remember")
                    .label(REMEMBER)
                    .checked(self.remember)
                    .disabled(busy)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.remember = *checked;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("sign-in-forgot")
                    .link()
                    .label(FORGOT)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(SignInPageEvent::ForgotPassword))),
            );
        // A loading button shows its spinner in place of its icon, so the busy button gets one;
        // its label says what is under way.
        let submit = Button::new("sign-in-submit")
            .primary()
            .w_full()
            .label(if busy { SIGNING_IN } else { SUBMIT })
            .when(busy, |button| button.icon(Spinner::new()))
            .loading(busy)
            .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)));
        let divider = h_flex()
            .gap_2()
            .child(Separator::horizontal().flex_1())
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(DIVIDER),
            )
            .child(Separator::horizontal().flex_1());
        let providers = sign_in.providers.iter().enumerate().map(|(ix, provider)| {
            let id = provider.id.clone();
            Button::new(("sign-in-provider", ix))
                .outline()
                .flex_basis(px(PROVIDER_MIN_WIDTH))
                .flex_grow(1.)
                .icon(Icon::new(provider.icon).small())
                .label(provider.label.clone())
                .disabled(busy)
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(SignInPageEvent::ProviderChosen(id.clone()))
                }))
        });

        let card = v_flex()
            .w_full()
            .max_w(px(CARD_WIDTH))
            .gap_4()
            .p_8()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .child(
                v_flex()
                    .items_center()
                    .gap_4()
                    .pb_2()
                    .child(mark)
                    .child(heading),
            )
            .children(
                self.refusal
                    .clone()
                    .map(|message| Alert::error("sign-in-refused", message).small()),
            )
            .child(form)
            .child(options)
            .child(submit)
            .when(!sign_in.providers.is_empty(), |card| {
                card.child(divider)
                    .child(h_flex().flex_wrap().gap_2().children(providers))
            });

        // The page scrolls once it is shorter than the card, and centres the card otherwise.
        v_flex()
            .id("sign-in-page")
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                v_flex()
                    .flex_shrink_0()
                    .w_full()
                    .min_h_full()
                    .items_center()
                    .justify_center()
                    .gap_4()
                    .p_6()
                    .child(card)
                    .child(
                        h_flex()
                            .flex_wrap()
                            .justify_center()
                            .gap_1()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(NO_ACCOUNT)
                            .child(Button::new("sign-in-create").link().label(CREATE).on_click(
                                cx.listener(|_, _, _, cx| cx.emit(SignInPageEvent::CreateAccount)),
                            )),
                    ),
            )
            .overflow_y_scrollbar()
    }
}

#[cfg(test)]
mod tests {
    use super::{Problems, problems};

    #[test]
    fn complete_credentials_have_no_problems() {
        assert_eq!(problems("ada@example.com", "hunter22"), Problems::default());
        assert_eq!(
            problems("  ada@mail.example.org ", " "),
            Problems::default()
        );
    }

    #[test]
    fn empty_fields_are_named() {
        let found = problems("", "");
        assert_eq!(found.email, Some("Enter your email address."));
        assert_eq!(found.password, Some("Enter your password."));
        assert!(problems("   ", "x").email.is_some());
    }

    #[test]
    fn incomplete_email_addresses_are_refused() {
        for email in [
            "ada",
            "@example.com",
            "ada@",
            "ada@example",
            "ada@.com",
            "ada@example.",
            "ada@@example.com",
            "ada lovelace@example.com",
        ] {
            let found = problems(email, "hunter22");
            assert!(found.email.is_some(), "{email:?}");
            assert_eq!(found.password, None);
        }
    }
}
