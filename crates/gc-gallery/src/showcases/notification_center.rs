//! A caller-grouped notification list. Tabs, read actions and dismiss update the live view. Each
//! update names its sender and time; a failed export offers Retry export, and the demo answers
//! it as the application would, with the export done. Times are fixed strings: no clock.
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Subscription, Window,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::notification_center::{
    Notification, NotificationCenter, NotificationEvent, NotificationKind,
};

/// The failed export, and what it becomes once Retry export has run.
const EXPORT: u64 = 2;

struct Demo {
    center: Entity<NotificationCenter>,
    _events: Subscription,
}
impl Render for Demo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(self.center.clone())
    }
}
fn items() -> Vec<Notification> {
    vec![
        Notification {
            id: 1,
            title: "Your review is requested".into(),
            detail: "Grace shared the workspace navigation proposal.".into(),
            group: "Today".into(),
            unread: true,
            from: Some("Grace Hopper".into()),
            time: Some("9:41".into()),
            action: Some("Open review".into()),
            ..Notification::default()
        },
        Notification {
            id: EXPORT,
            title: "Export failed".into(),
            detail: "The November report could not be written: the disk is full.".into(),
            group: "Today".into(),
            unread: true,
            from: Some("Export service".into()),
            time: Some("9:12".into()),
            kind: NotificationKind::Failure,
            action: Some("Retry export".into()),
        },
        Notification {
            id: 3,
            title: "Welcome to the design team".into(),
            detail: "You now have access to shared projects and resources.".into(),
            group: "Today".into(),
            unread: false,
            from: Some("Ada Lovelace".into()),
            time: Some("8:30".into()),
            ..Notification::default()
        },
        Notification {
            id: 4,
            title: "Search improvements shipped".into(),
            detail: "The latest release includes faster results and keyboard navigation.".into(),
            group: "Earlier".into(),
            unread: true,
            from: Some("Release bot".into()),
            time: Some("Mon".into()),
            kind: NotificationKind::Success,
            ..Notification::default()
        },
        Notification {
            id: 5,
            title: "Storage almost full".into(),
            detail: "Eight projects use 92% of the team's storage.".into(),
            group: "Earlier".into(),
            unread: false,
            from: Some("Workspace".into()),
            time: Some("Sun".into()),
            kind: NotificationKind::Warning,
            ..Notification::default()
        },
    ]
}
fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let center = cx.new(|_| NotificationCenter::new(items()));
        let _events = cx.subscribe(&center, |_, center, event: &NotificationEvent, cx| {
            // A real application runs the export again and reports how it went; other actions
            // open what they name.
            if *event == NotificationEvent::Action(EXPORT) {
                center.update(cx, |center, cx| {
                    let items = center
                        .notifications()
                        .iter()
                        .cloned()
                        .map(|item| {
                            if item.id != EXPORT {
                                return item;
                            }
                            Notification {
                                title: "Export is ready".into(),
                                detail: "The November report is ready to download.".into(),
                                time: Some("9:44".into()),
                                kind: NotificationKind::Success,
                                action: None,
                                ..item
                            }
                        })
                        .collect();
                    center.set_notifications(items, cx);
                });
            }
        });
        Demo { center, _events }
    })
    .into()
}
pub fn showcase() -> Showcase {
    Showcase {
        id: "notification-center",
        title: "Notification center",
        subject: Subject::Template("notification-center"),
        size: (880, 680),
        source: include_str!("notification_center.rs"),
        build,
    }
}
