//! The `log-view` block paired with the `find-bar` template. The application searches: it gives
//! the bar the log's text (each line without its escapes, one per line), turns the bar's matches
//! into marks of the view and reveals the current one, which stops following. Enter and
//! Shift+Enter in the bar step through the marks; Escape closes the bar, clears the marks and
//! puts the keyboard back in the lines, where Ctrl+F or the view's Find button opens it again.
//! The line under the view says what was heard.

use std::ops::Range;
use std::rc::Rc;

use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::find_bar::{FindBar, FindBarEvent};
use gc_templates::log_view::{LogBar, LogMark, LogSource, LogView, LogViewEvent, strip_escapes};

use super::log_view::{ServiceLog, heard};

const LINES: usize = 320;
const QUERY: &str = "orders";
/// The application's cursor, on line 150: the first match after it becomes current.
const CURSOR_LINE: usize = 150;

/// The text the bar searches, and where each line starts in it.
struct Searched {
    text: String,
    starts: Vec<usize>,
}

impl Searched {
    fn new(source: &dyn LogSource) -> Self {
        let mut text = String::new();
        let mut starts = Vec::with_capacity(source.len());
        for index in 0..source.len() {
            if index > 0 {
                text.push('\n');
            }
            starts.push(text.len());
            text.push_str(&strip_escapes(&source.line(index).text));
        }
        Self { text, starts }
    }

    /// A match of the bar (bytes of the text) as a mark of the view (a line and characters).
    fn mark(&self, range: &Range<usize>) -> LogMark {
        let line = self.starts.partition_point(|start| *start <= range.start) - 1;
        let start = self.text[self.starts[line]..range.start].chars().count();
        LogMark {
            line,
            start,
            end: start + self.text[range.clone()].chars().count(),
        }
    }
}

struct MarksDemo {
    log: Entity<LogView>,
    find: Entity<FindBar>,
    searched: Rc<Searched>,
    open: bool,
    last: Option<SharedString>,
    _events: [Subscription; 2],
}

impl MarksDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let source = ServiceLog {
            process: 0,
            first: 0,
            len: LINES,
        };
        let searched = Rc::new(Searched::new(&source));
        let bar = LogBar {
            title: "api logs".into(),
            follow: true,
            time: true,
            ..LogBar::default()
        };
        let log = cx.new(|cx| {
            let mut log = LogView::new(bar, window, cx);
            log.set_source(Rc::new(source), 0, cx);
            log
        });
        let text = SharedString::from(searched.text.clone());
        let cursor = searched.starts[CURSOR_LINE];
        let find = cx.new(|cx| {
            let mut find = FindBar::new(window, cx);
            find.set_text(text, cursor, cx);
            find.set_query(QUERY, window, cx);
            find
        });
        let log_events = cx.subscribe_in(&log, window, Self::on_log_event);
        let find_events = cx.subscribe_in(&find, window, Self::on_find_event);
        let mut demo = Self {
            log,
            find,
            searched,
            open: true,
            last: None,
            _events: [log_events, find_events],
        };
        demo.show_marks(cx);
        demo
    }

    /// Marks every match of the bar in the view and reveals the current one.
    fn show_marks(&mut self, cx: &mut Context<Self>) {
        let find = self.find.read(cx);
        let current = find.current_match();
        let marks: Vec<LogMark> = find
            .matches()
            .iter()
            .map(|range| self.searched.mark(range))
            .collect();
        let position = current
            .as_ref()
            .and_then(|current| find.matches().iter().position(|range| range == current));
        let revealed = position.map(|position| marks[position].line);
        self.log.update(cx, |log, cx| {
            log.set_marks(marks, position, cx);
            if let Some(line) = revealed {
                log.reveal(line, cx);
            }
        });
    }

    fn on_log_event(
        &mut self,
        _: &Entity<LogView>,
        event: &LogViewEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if *event == LogViewEvent::FindRequested {
            self.open = true;
            self.find.update(cx, |find, cx| find.focus(window, cx));
            self.show_marks(cx);
        }
        self.last = Some(heard(event));
        cx.notify();
    }

    fn on_find_event(
        &mut self,
        _: &Entity<FindBar>,
        event: &FindBarEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.last = Some(match event {
            FindBarEvent::QueryChanged { matches, .. } => {
                self.show_marks(cx);
                format!("{} matches marked", matches.len()).into()
            }
            FindBarEvent::Stepped(range) => {
                self.show_marks(cx);
                format!("Revealed line {}", self.searched.mark(range).line + 1).into()
            }
            FindBarEvent::Closed => {
                self.open = false;
                self.log.update(cx, |log, cx| {
                    log.set_marks(Vec::new(), None, cx);
                    log.focus(window, cx);
                });
                "Find closed, marks cleared".into()
            }
        });
        cx.notify();
    }
}

impl Render for MarksDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let find = self.open.then(|| self.find.clone());
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_2()
                .child(
                    v_flex()
                        .flex_1()
                        .min_h_0()
                        .border_1()
                        .border_color(theme.border)
                        .overflow_hidden()
                        .children(find)
                        .child(div().flex_1().min_h_0().child(self.log.clone())),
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
    cx.new(|cx| MarksDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "log-view-marks",
        title: "Log view with find",
        subject: Subject::Template("log-view"),
        size: (900, 540),
        source: include_str!("log_view_marks.rs"),
        build,
    }
}
