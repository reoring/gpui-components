//! The `log-view` block over a log that ended: the process exited after an error, its lines stay
//! and a notice over them says so. The Previous switch shows the run before it, which ended
//! cleanly (its notice is neutral), and back. The line under the view says what was heard.

use std::rc::Rc;

use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::log_view::{LogBar, LogLine, LogNotice, LogSource, LogView, LogViewEvent, Tone};

use super::log_view::{heard, service_line};

/// Lines of the current run before its last ones, and of the previous run.
const CURRENT: usize = 150;
const PREVIOUS: usize = 90;
/// Where the previous run starts in the service's log, so its lines differ from the current's.
const PREVIOUS_FIRST: usize = 2_000;

/// A run of the service's log and the lines it ended with.
struct EndedLog {
    first: usize,
    len: usize,
    ending: Vec<LogLine>,
}

impl LogSource for EndedLog {
    fn len(&self) -> usize {
        self.len + self.ending.len()
    }

    fn line(&self, index: usize) -> LogLine {
        match index.checked_sub(self.len) {
            Some(last) => self.ending[last].clone(),
            None => service_line(0, self.first + index),
        }
    }
}

fn line(time: &str, text: &str, tone: Tone) -> LogLine {
    LogLine {
        text: text.to_owned().into(),
        time: time.to_owned().into(),
        tone,
    }
}

/// The current run, which failed, and its notice.
fn current() -> (EndedLog, LogNotice) {
    let log = EndedLog {
        first: 0,
        len: CURRENT,
        ending: vec![
            line(
                "09:14:55.640",
                "\u{1b}[1;31mERROR\u{1b}[0m database \"orders\": connection refused (10.0.4.12:5432)",
                Tone::Critical,
            ),
            line(
                "09:14:55.641",
                "\u{1b}[1;31mFATAL\u{1b}[0m cannot serve without the orders database, exiting",
                Tone::Critical,
            ),
            line("09:14:55.652", "process exited with code 1", Tone::Neutral),
        ],
    };
    let notice = LogNotice {
        tone: Tone::Critical,
        text: "The process exited with code 1; its last lines stay below.".into(),
    };
    (log, notice)
}

/// The run before it, which was stopped cleanly, and its notice.
fn previous() -> (EndedLog, LogNotice) {
    let log = EndedLog {
        first: PREVIOUS_FIRST,
        len: PREVIOUS,
        ending: vec![
            line(
                "09:26:51.006",
                "\u{1b}[32mINFO\u{1b}[0m  received SIGTERM, draining connections",
                Tone::Neutral,
            ),
            line("09:26:51.410", "process exited with code 0", Tone::Neutral),
        ],
    };
    let notice = LogNotice {
        tone: Tone::Neutral,
        text: "The previous run, stopped cleanly with code 0.".into(),
    };
    (log, notice)
}

struct EndedDemo {
    log: Entity<LogView>,
    /// The length of the run shown: all of it leaves when the other run is shown.
    shown: usize,
    last: Option<SharedString>,
    _events: Subscription,
}

impl EndedDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let bar = LogBar {
            title: "api logs".into(),
            follow: true,
            time: true,
            previous: Some(false),
            ..LogBar::default()
        };
        let (source, notice) = current();
        let shown = source.len();
        let log = cx.new(|cx| {
            let mut log = LogView::new(bar, window, cx);
            log.set_source(Rc::new(source), 0, cx);
            log.set_notice(Some(notice), cx);
            log
        });
        let _events = cx.subscribe(&log, |this: &mut Self, log, event: &LogViewEvent, cx| {
            if let LogViewEvent::PreviousChanged(on) = event {
                let (source, notice) = if *on { previous() } else { current() };
                let dropped = std::mem::replace(&mut this.shown, source.len());
                log.update(cx, |log, cx| {
                    log.set_source(Rc::new(source), dropped, cx);
                    log.set_notice(Some(notice), cx);
                });
            }
            this.last = Some(heard(event));
            cx.notify();
        });
        Self {
            log,
            shown,
            last: None,
            _events,
        }
    }
}

impl Render for EndedDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_2()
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
    cx.new(|cx| EndedDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "log-view-ended",
        title: "Log view, ended",
        subject: Subject::Template("log-view"),
        size: (900, 540),
        source: include_str!("log_view_ended.rs"),
        build,
    }
}
