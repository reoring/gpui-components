//! The `page-header` block of a pod whose actions the person may not all take: Logs, Shell drawn
//! disabled with the reason in its tooltip (and as its accessible description), Restart, and
//! Delete drawn as destructive, last because that is where this page puts it. Pressing Shell
//! reports nothing; Back, copy and the other actions are reported on the line under the page.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::page_header::{
    Header, HeaderAction, HeaderStatus, MetaPart, PageHeader, PageHeaderEvent, Tone,
};

fn header() -> Header {
    Header {
        title: "web-7d9f8c6b5-x2kqp".into(),
        meta: vec![
            MetaPart::new("Pod"),
            MetaPart::new("shop"),
            MetaPart::new("3d").icon(IconName::Clock),
        ],
        status: Some(HeaderStatus {
            text: "Running · 2/2 ready".into(),
            tone: Tone::Positive,
        }),
        notice: None,
        actions: vec![
            HeaderAction::new("logs", "Logs").icon(IconName::ScrollText),
            HeaderAction::new("shell", "Shell")
                .icon(IconName::SquareTerminal)
                .disabled("Your account may not exec into pods in shop."),
            HeaderAction::new("restart", "Restart").icon(IconName::RotateCw),
            HeaderAction::new("delete", "Delete")
                .icon(IconName::Delete)
                .destructive(),
        ],
    }
}

struct PageHeaderActions {
    header: Entity<PageHeader>,
    last: Option<SharedString>,
    _events: Subscription,
}

impl PageHeaderActions {
    fn on_event(&mut self, event: &PageHeaderEvent, cx: &mut Context<Self>) {
        let last: SharedString = match event {
            PageHeaderEvent::BackRequested => "Back".into(),
            PageHeaderEvent::Copied(title) => format!("Copied {title}").into(),
            PageHeaderEvent::ActionInvoked(id) => format!("Action: {id}").into(),
        };
        self.last = Some(last);
        cx.notify();
    }
}

impl Render for PageHeaderActions {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let last = self.last.clone().unwrap_or_default();
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_2()
                .child(
                    v_flex()
                        .flex_1()
                        .border_1()
                        .border_color(theme.border)
                        .overflow_hidden()
                        .child(self.header.clone())
                        .child(div().flex_1()),
                )
                .child(
                    div()
                        .id("last")
                        .role(Role::Status)
                        .aria_label(last.clone())
                        .h_4()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(last),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let header = cx.new(|_| PageHeader::new(header()));
        let _events = cx.subscribe(&header, |this: &mut PageHeaderActions, _, event, cx| {
            this.on_event(event, cx);
        });
        PageHeaderActions {
            header,
            last: None,
            _events,
        }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "page-header-actions",
        title: "Page header, a denied and a destructive action",
        subject: Subject::Template("page-header"),
        size: (900, 220),
        source: include_str!("page_header_actions.rs"),
        build,
    }
}
