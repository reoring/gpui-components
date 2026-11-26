//! The `page-header` block at the top of a running job's page: Back, the job's name with its copy
//! button, the meta line `Job · billing · ◷ 2d4h`, a positive status, and the job's actions.
//! Press Pause: the status turns muted and the action becomes Resume. Back, copy and Logs are
//! reported on the line under the page.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::page_header::{
    Header, HeaderAction, HeaderStatus, MetaPart, PageHeader, PageHeaderEvent, Tone,
};

fn header(paused: bool) -> Header {
    let (status, tone, toggle) = if paused {
        ("Paused · step 2 of 3", Tone::Muted, ("resume", "Resume"))
    } else {
        ("Running · step 2 of 3", Tone::Positive, ("pause", "Pause"))
    };
    let toggle_icon = if paused {
        IconName::Play
    } else {
        IconName::Pause
    };
    Header {
        title: "invoice-export-6d8c9f7b5d-q8m7r".into(),
        meta: vec![
            MetaPart::new("Job"),
            MetaPart::new("billing"),
            MetaPart::new("2d4h").icon(IconName::Clock),
        ],
        status: Some(HeaderStatus {
            text: status.into(),
            tone,
        }),
        notice: None,
        actions: vec![
            HeaderAction::new("logs", "Logs").icon(IconName::ScrollText),
            HeaderAction::new(toggle.0, toggle.1).icon(toggle_icon),
        ],
    }
}

struct PageHeaderDemo {
    header: Entity<PageHeader>,
    paused: bool,
    last: Option<SharedString>,
    _events: Subscription,
}

impl PageHeaderDemo {
    fn on_event(&mut self, event: &PageHeaderEvent, cx: &mut Context<Self>) {
        let last: SharedString = match event {
            PageHeaderEvent::BackRequested => "Back".into(),
            PageHeaderEvent::Copied(title) => format!("Copied {title}").into(),
            PageHeaderEvent::ActionInvoked(id) => {
                if id == "pause" || id == "resume" {
                    self.paused = id == "pause";
                    let header = header(self.paused);
                    self.header
                        .update(cx, |view, cx| view.set_header(header, cx));
                }
                format!("Action: {id}").into()
            }
        };
        self.last = Some(last);
        cx.notify();
    }
}

impl Render for PageHeaderDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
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
                        .h_4()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .children(self.last.clone()),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let header = cx.new(|_| PageHeader::new(header(false)));
        let _events = cx.subscribe(&header, |this: &mut PageHeaderDemo, _, event, cx| {
            this.on_event(event, cx);
        });
        PageHeaderDemo {
            header,
            paused: false,
            last: None,
            _events,
        }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "page-header",
        title: "Page header",
        subject: Subject::Template("page-header"),
        size: (900, 220),
        source: include_str!("page_header.rs"),
        build,
    }
}
