//! A caller-grouped notification list. Tabs, read actions and dismiss update the live view.
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Window,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::notification_center::{Notification, NotificationCenter};
struct Demo {
    center: Entity<NotificationCenter>,
}
impl Render for Demo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(self.center.clone())
    }
}
fn build(_: &mut Window, cx: &mut App) -> AnyView {
    let items = vec![
        Notification {
            id: 1,
            title: "Your review is requested".into(),
            detail: "Grace shared the workspace navigation proposal.".into(),
            group: "Today".into(),
            unread: true,
        },
        Notification {
            id: 2,
            title: "Export is ready".into(),
            detail: "The November report is ready to download.".into(),
            group: "Today".into(),
            unread: true,
        },
        Notification {
            id: 3,
            title: "Welcome to the design team".into(),
            detail: "You now have access to shared projects and resources.".into(),
            group: "Today".into(),
            unread: false,
        },
        Notification {
            id: 4,
            title: "Search improvements shipped".into(),
            detail: "The latest release includes faster results and keyboard navigation.".into(),
            group: "Earlier".into(),
            unread: true,
        },
        Notification {
            id: 5,
            title: "Weekly summary".into(),
            detail: "Eight tasks completed across three projects.".into(),
            group: "Earlier".into(),
            unread: false,
        },
    ];
    cx.new(|cx| Demo {
        center: cx.new(|_| NotificationCenter::new(items)),
    })
    .into()
}
pub fn showcase() -> Showcase {
    Showcase {
        id: "notification-center",
        title: "Notification center · grouped updates",
        subject: Subject::Template("notification-center"),
        size: (880, 680),
        source: include_str!("notification_center.rs"),
        build,
    }
}
