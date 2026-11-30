//! The `page-header` block of a job that no longer exists: no status and no age, a critical
//! notice that the page shows the job's last known state, Logs still offered and Pause drawn
//! disabled, saying why in its tooltip. Back, copy and Logs are reported on the line under the
//! page.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::page_header::{
    Header, HeaderAction, HeaderNotice, MetaPart, PageHeader, PageHeaderEvent, Tone,
};

fn header() -> Header {
    Header {
        title: "invoice-export-6d8c9f7b5d-q8m7r".into(),
        meta: vec![MetaPart::new("Job"), MetaPart::new("billing")],
        status: None,
        notice: Some(HeaderNotice {
            text: "Deleted · showing its last known state".into(),
            tone: Tone::Critical,
        }),
        actions: vec![
            HeaderAction::new("logs", "Logs").icon(IconName::ScrollText),
            HeaderAction::new("pause", "Pause")
                .icon(IconName::Pause)
                .disabled("The job no longer exists"),
        ],
    }
}

struct PageHeaderNotice {
    header: Entity<PageHeader>,
    last: Option<SharedString>,
    _events: Subscription,
}

impl PageHeaderNotice {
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

impl Render for PageHeaderNotice {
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
        let header = cx.new(|_| PageHeader::new(header()));
        let _events = cx.subscribe(&header, |this: &mut PageHeaderNotice, _, event, cx| {
            this.on_event(event, cx);
        });
        PageHeaderNotice {
            header,
            last: None,
            _events,
        }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "page-header-notice",
        title: "Page header, with a notice",
        subject: Subject::Template("page-header"),
        size: (900, 220),
        source: include_str!("page_header_notice.rs"),
        build,
    }
}
