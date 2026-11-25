//! A caller-grouped notification list. Tabs, read actions and dismiss update the live view.
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Window,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::notification_center::NotificationCenter;
struct Demo {
    center: Entity<NotificationCenter>,
}
impl Render for Demo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(self.center.clone())
    }
}
fn build(_: &mut Window, cx: &mut App) -> AnyView {
    let items = Vec::new();
    cx.new(|cx| Demo {
        center: cx.new(|_| NotificationCenter::new(items)),
    })
    .into()
}
pub fn showcase() -> Showcase {
    Showcase {
        id: "notification-center-empty",
        title: "Notification center · all caught up",
        subject: Subject::Template("notification-center"),
        size: (880, 680),
        source: include_str!("notification_center_empty.rs"),
        build,
    }
}
