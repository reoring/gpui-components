//! Usage example of the `profile-page` template: a saved profile with a restored draft that
//! changes the job title and the bio, so the footer counts two unsaved changes. Save stores the
//! edit; Delete account is reported in the corner, where an application would confirm it.

use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::profile_page::{Profile, ProfilePage, ProfilePageEvent};

const TIME_ZONES: [&str; 6] = [
    "America/Los_Angeles",
    "America/New_York",
    "Europe/London",
    "Europe/Berlin",
    "Asia/Tokyo",
    "Australia/Sydney",
];

struct ProfilePageDemo {
    page: Entity<ProfilePage>,
    last: Option<SharedString>,
    _events: Subscription,
}

impl ProfilePageDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let saved = Profile {
            name: "Ada Lovelace".into(),
            email: "ada@example.com".into(),
            job_title: "Analyst".into(),
            time_zone: "Europe/London".into(),
            bio: "Writes notes on the Analytical Engine.".into(),
        };
        let draft = Profile {
            job_title: "Mathematician".into(),
            bio: "Writes notes on the Analytical Engine, including the first published program."
                .into(),
            ..saved.clone()
        };
        let zones = TIME_ZONES.iter().map(|&zone| zone.into()).collect();
        let page = cx.new(|cx| {
            let mut page = ProfilePage::new(saved, zones, window, cx);
            page.set_fields(&draft, window, cx);
            page
        });
        let _events = cx.subscribe(&page, |this, _, event: &ProfilePageEvent, cx| {
            this.last = Some(match event {
                ProfilePageEvent::Saved(profile) => {
                    format!("Stored the profile of {}", profile.name).into()
                }
                ProfilePageEvent::DeleteAccount => "Delete account pressed: confirm first".into(),
            });
            cx.notify();
        });
        Self {
            page,
            last: None,
            _events,
        }
    }
}

impl Render for ProfilePageDemo {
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
                div()
                    .absolute()
                    .top_1()
                    .right_6()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(last)
            }))
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| ProfilePageDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "profile-page",
        title: "Profile page",
        subject: Subject::Template("profile-page"),
        size: (800, 760),
        source: include_str!("profile_page.rs"),
        build,
    }
}
