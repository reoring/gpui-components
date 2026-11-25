//! The `sign-in-page` template after a refused sign-in: the application answered `Submitted`
//! with `refuse`, so the reason shows above the fields and both fields keep their text. Editing
//! a field hides the message; this example refuses every sign-in, so Sign in brings it back.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::sign_in_page::{Provider, SignIn, SignInPage, SignInPageEvent};

const REFUSAL: &str = "Incorrect email or password. Check both and try again.";

struct SignInPageErrorDemo {
    page: Entity<SignInPage>,
    _events: Subscription,
}

impl SignInPageErrorDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let sign_in = SignIn {
            icon: IconName::Hexagon,
            product: "Acme".into(),
            title: "Welcome back".into(),
            subtitle: "Sign in to continue to your workspace".into(),
            remember: false,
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
        };
        let page = cx.new(|cx| {
            let mut page = SignInPage::new(sign_in, window, cx);
            page.fill("ada@example.com", "hunter22", window, cx);
            page.refuse(REFUSAL, cx);
            page
        });
        // A real application checks the credentials and refuses only wrong ones.
        let _events = cx.subscribe(&page, |_, page, event: &SignInPageEvent, cx| {
            if let SignInPageEvent::Submitted { .. } = event {
                page.update(cx, |page, cx| page.refuse(REFUSAL, cx));
            }
        });
        Self { page, _events }
    }
}

impl Render for SignInPageErrorDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx).child(
            div()
                .size_full()
                .border_1()
                .border_color(theme.border)
                .rounded(theme.radius_lg)
                .overflow_hidden()
                .child(self.page.clone()),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| SignInPageErrorDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "sign-in-page-error",
        title: "Sign-in page, refused",
        subject: Subject::Template("sign-in-page"),
        size: (560, 760),
        source: include_str!("sign_in_page_error.rs"),
        build,
    }
}
