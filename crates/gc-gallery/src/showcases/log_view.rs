//! The `log-view` block over a few hundred lines of a generic service's log: times in their
//! column, levels and request ids in ANSI colour, a warning and an error line marked on their
//! leading edge, a long line that scrolls sideways, and a select of the service's three
//! processes. The lines come from an arithmetic [`ServiceLog`]: every line is computed from its
//! number, so nothing is stored per line. Every control is heard by the line under the view;
//! picking another process shows its log.

use std::rc::Rc;

use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::log_view::{LogBar, LogLine, LogSource, LogView, LogViewEvent, Tone};

/// The processes of the service, as the source select names them.
pub const PROCESSES: [&str; 3] = ["api", "worker", "proxy"];
const LINES: usize = 320;

/// Lines `first..first + len` of process `process`'s log, computed from their numbers.
#[derive(Clone, Copy)]
pub struct ServiceLog {
    pub process: usize,
    pub first: usize,
    pub len: usize,
}

impl LogSource for ServiceLog {
    fn len(&self) -> usize {
        self.len
    }

    fn line(&self, index: usize) -> LogLine {
        service_line(self.process, self.first + index)
    }
}

/// `HH:MM:SS.mmm` of line `n`: the log starts at 09:14:00 and a line comes every 0.37 s.
fn time(n: usize) -> SharedString {
    let millis = 9 * 3_600_000 + 14 * 60_000 + n * 370;
    let (hours, rest) = (millis / 3_600_000, millis % 3_600_000);
    let (minutes, rest) = (rest / 60_000, rest % 60_000);
    format!(
        "{hours:02}:{minutes:02}:{:02}.{:03}",
        rest / 1_000,
        rest % 1_000
    )
    .into()
}

/// Line `n` of process `process`: mostly requests, a warning every 37 lines, an error every 113
/// (from the 41st), a long line every 50.
pub fn service_line(process: usize, n: usize) -> LogLine {
    let id = format!(
        "\u{1b}[36mreq-{:05x}\u{1b}[0m",
        (n * 7_919 + process * 104_729) % 0xf_ffff
    );
    let path = [
        "/api/orders",
        "/api/cart",
        "/api/users/me",
        "/healthz",
        "/api/search",
    ][n % 5];
    let millis = 3 + (n * 37 + process * 11) % 180;
    let (text, tone) = if n % 113 == 40 {
        (
            format!(
                "\u{1b}[1;31mERROR\u{1b}[0m {id} upstream \"inventory\" timeout after 5000ms, \
                 giving up"
            ),
            Tone::Critical,
        )
    } else if n % 37 == 20 {
        (
            format!("\u{1b}[33mWARN\u{1b}[0m  {id} slow query on orders: {millis}ms (limit 100ms)"),
            Tone::Warning,
        )
    } else if n % 50 == 7 {
        (
            format!(
                "\u{1b}[32mINFO\u{1b}[0m  config reloaded: pool.max=64 pool.idle=8 \
                 cache.ttl=300s cache.size=4096 retry.max=3 retry.backoff=200ms \
                 tls.min=1.2 features=[search-v2, async-export, cart-merge] \
                 {} process={}",
                "\u{1b}[2mchecksum=9f3c1e7a\u{1b}[0m", PROCESSES[process]
            ),
            Tone::Neutral,
        )
    } else if n % 9 == 4 {
        (
            format!("\u{1b}[90mDEBUG\u{1b}[0m {id} cache hit {path} ({millis}us)"),
            Tone::Neutral,
        )
    } else {
        let status = if n % 23 == 11 { 404 } else { 200 };
        (
            format!("\u{1b}[32mINFO\u{1b}[0m  {id} GET {path} {status} {millis}ms"),
            Tone::Neutral,
        )
    };
    LogLine {
        text: text.into(),
        time: time(n),
        tone,
    }
}

/// What the line under the view says of an event.
pub fn heard(event: &LogViewEvent) -> SharedString {
    match event {
        LogViewEvent::FollowChanged(true) => "Following the newest line".into(),
        LogViewEvent::FollowChanged(false) => "Stopped following".into(),
        LogViewEvent::TimeChanged(on) => {
            format!("Times {}", if *on { "shown" } else { "hidden" }).into()
        }
        LogViewEvent::SourceChanged(ix) => format!("Showing {}", PROCESSES[*ix]).into(),
        LogViewEvent::PreviousChanged(on) => format!(
            "Showing the {} run",
            if *on { "previous" } else { "current" }
        )
        .into(),
        LogViewEvent::FindRequested => "Find requested".into(),
        LogViewEvent::Copied { lines } => format!("Copied {lines} lines").into(),
    }
}

struct LogViewDemo {
    log: Entity<LogView>,
    last: Option<SharedString>,
    _events: Subscription,
}

impl LogViewDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let bar = LogBar {
            title: "storefront logs".into(),
            sources: PROCESSES
                .iter()
                .map(|name| SharedString::from(*name))
                .collect(),
            source: 0,
            follow: true,
            time: true,
            previous: None,
        };
        let log = cx.new(|cx| {
            let mut log = LogView::new(bar, window, cx);
            log.set_source(
                Rc::new(ServiceLog {
                    process: 0,
                    first: 0,
                    len: LINES,
                }),
                0,
                cx,
            );
            log
        });
        let _events = cx.subscribe(&log, |this, log, event: &LogViewEvent, cx| {
            if let LogViewEvent::SourceChanged(process) = event {
                // Another process's log altogether: nothing of the old one stays.
                let source = ServiceLog {
                    process: *process,
                    first: 0,
                    len: LINES,
                };
                log.update(cx, |log, cx| log.set_source(Rc::new(source), LINES, cx));
            }
            this.last = Some(heard(event));
            cx.notify();
        });
        Self {
            log,
            last: None,
            _events,
        }
    }
}

impl Render for LogViewDemo {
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
    cx.new(|cx| LogViewDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "log-view",
        title: "Log view",
        subject: Subject::Template("log-view"),
        size: (900, 540),
        source: include_str!("log_view.rs"),
        build,
    }
}
