//! Usage example of the `sign-in-page` template: the page as someone fills it in, with an
//! incomplete email address that the field already explains. Sign in turns the page busy; the
//! application would authenticate now, and this example offers a Cancel that ends the busy state.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex};
use gc_showcase::gpui_kit::prelude::FluentBuilder as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::sign_in_page::{Provider, SignIn, SignInPage, SignInPageEvent};

fn acme() -> SignIn {
    SignIn {
        icon: IconName::Hexagon,
        product: "Acme".into(),
        title: "Welcome back".into(),
        subtitle: "Sign in to continue to your workspace".into(),
        remember: true,
        providers: vec![
            Provider {
                id: "github".into(),
                label: "GitHub".into(),
                icon: IconName::Github,
            },
            Provider {
                id: "sso".into(),
                label: "Single sign-on".into(),
                icon: IconName::KeyRound,
            },
        ],
    }
}

struct SignInPageDemo {
    page: Entity<SignInPage>,
    /// What the last event asked for; a real application acts on it instead.
    last: Option<SharedString>,
    busy: bool,
    _events: Subscription,
}

impl SignInPageDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let page = cx.new(|cx| {
            let mut page = SignInPage::new(acme(), window, cx);
            page.fill("ada@example", "", window, cx);
            page
        });
        let _events = cx.subscribe(&page, |this, _, event: &SignInPageEvent, cx| {
            this.busy = matches!(event, SignInPageEvent::Submitted { .. });
            this.last = Some(match event {
                SignInPageEvent::Submitted { email, .. } => format!("Signing in {email}…").into(),
                SignInPageEvent::ProviderChosen(id) => format!("Provider chosen: {id}").into(),
                SignInPageEvent::ForgotPassword => "Forgot password pressed".into(),
                SignInPageEvent::CreateAccount => "Create account pressed".into(),
            });
            cx.notify();
        });
        Self {
            page,
            last: None,
            busy: false,
            _events,
        }
    }
}

impl Render for SignInPageDemo {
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
                h_flex()
                    .absolute()
                    .top_1()
                    .right_6()
                    .gap_2()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(last)
                    .when(self.busy, |row| {
                        row.child(
                            Button::new("demo-cancel")
                                .ghost()
                                .xsmall()
                                .label("Cancel")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.page.update(cx, |page, cx| page.set_busy(false, cx));
                                    (this.busy, this.last) = (false, None);
                                    cx.notify();
                                })),
                        )
                    })
            }))
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| SignInPageDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "sign-in-page",
        title: "Sign-in page",
        subject: Subject::Template("sign-in-page"),
        size: (560, 720),
        source: include_str!("sign_in_page.rs"),
        build,
    }
}
