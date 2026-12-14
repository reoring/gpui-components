//! The `page-header` block in a region 520 pixels wide with a long name: the title wraps onto
//! two lines and only then is cut at the end (whole in its tooltip and accessible name, and in
//! what the copy button copies) while Back, the copy button and the action keep their room; the
//! meta line wraps between its parts and the status is a warning. Back, copy and Logs are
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

fn header() -> Header {
    Header {
        title: "invoice-export-for-enterprise-customers-6d8c9f7b5d-x2k4p".into(),
        meta: vec![
            MetaPart::new("Job"),
            MetaPart::new("billing"),
            MetaPart::new("51m").icon(IconName::Clock),
        ],
        status: Some(HeaderStatus {
            text: "Waiting · attempt 4 in 40s".into(),
            tone: Tone::Warning,
        }),
        notice: None,
        actions: vec![HeaderAction::new("logs", "Logs").icon(IconName::ScrollText)],
    }
}

struct PageHeaderNarrow {
    header: Entity<PageHeader>,
    last: Option<SharedString>,
    _events: Subscription,
}

impl PageHeaderNarrow {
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

impl Render for PageHeaderNarrow {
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
                        .truncate()
                        .children(self.last.clone()),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let header = cx.new(|_| PageHeader::new(header()));
        let _events = cx.subscribe(&header, |this: &mut PageHeaderNarrow, _, event, cx| {
            this.on_event(event, cx);
        });
        PageHeaderNarrow {
            header,
            last: None,
            _events,
        }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "page-header-narrow",
        title: "Page header, narrow with a long title",
        subject: Subject::Template("page-header"),
        size: (520, 220),
        source: include_str!("page_header_narrow.rs"),
        build,
    }
}
