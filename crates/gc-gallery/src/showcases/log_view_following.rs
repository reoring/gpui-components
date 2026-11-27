//! The `log-view` block while lines arrive. The log keeps its last 400 lines, as a stream's
//! buffer does; Append 25 lines is the arrival (pressed, not timed). It opens scrolled up to an
//! early line, so it is not following and `Jump to latest` shows over the bottom edge: new
//! lines leave the lines in view where they are, even once lines leave the front. Jump to
//! latest, End or the Follow switch follow again; then each arrival keeps the newest line in
//! view, until a scroll up stops it. The line under the view says what was heard.

use std::rc::Rc;

use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, ClickEvent, Context, Entity, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::log_view::{LogBar, LogView, LogViewEvent};

use super::log_view::{ServiceLog, heard};

/// The most lines the buffer keeps.
const KEEP: usize = 400;
const START: usize = 180;
const ARRIVAL: usize = 25;
/// The line the view opens on.
const REVEALED: usize = 40;

struct FollowingDemo {
    log: Entity<LogView>,
    /// The buffer: lines `first..first + len` of the service's log.
    buffer: ServiceLog,
    last: Option<SharedString>,
    _events: Subscription,
}

impl FollowingDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let buffer = ServiceLog {
            process: 0,
            first: 0,
            len: START,
        };
        let bar = LogBar {
            title: "api logs".into(),
            follow: true,
            time: true,
            ..LogBar::default()
        };
        let log = cx.new(|cx| {
            let mut log = LogView::new(bar, window, cx);
            log.set_source(Rc::new(buffer), 0, cx);
            log.reveal(REVEALED, cx);
            log
        });
        let _events = cx.subscribe(&log, |this, _, event: &LogViewEvent, cx| {
            this.last = Some(heard(event));
            cx.notify();
        });
        Self {
            log,
            buffer,
            last: Some("Opened on an early line: not following".into()),
            _events,
        }
    }

    /// `ARRIVAL` new lines; the oldest leave once the buffer is full.
    fn append(&mut self, cx: &mut Context<Self>) {
        let total = self.buffer.len + ARRIVAL;
        let dropped = total.saturating_sub(KEEP);
        self.buffer.first += dropped;
        self.buffer.len = total - dropped;
        let source = self.buffer;
        self.log
            .update(cx, |log, cx| log.set_source(Rc::new(source), dropped, cx));
        let following = self.log.read(cx).bar().follow;
        self.last = Some(
            format!(
                "{ARRIVAL} lines arrived, {dropped} left the front; {}",
                if following {
                    "following"
                } else {
                    "the lines in view stay"
                }
            )
            .into(),
        );
        cx.notify();
    }
}

impl Render for FollowingDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_2()
                .child(
                    h_flex().child(
                        Button::new("append-lines")
                            .outline()
                            .small()
                            .icon(IconName::Plus)
                            .label(format!("Append {ARRIVAL} lines"))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.append(cx))),
                    ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .border_1()
                        .border_color(theme.border)
                        .overflow_hidden()
                        .child(self.log.clone()),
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

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| FollowingDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "log-view-following",
        title: "Log view, lines arriving",
        subject: Subject::Template("log-view"),
        size: (900, 540),
        source: include_str!("log_view_following.rs"),
        build,
    }
}
