//! The `log-view` block paired with the `find-bar` template, the application searching. The bar
//! only reports the query; the application matches its own lines, one at a time and without
//! their escapes ([`strip_escapes`], with the bar's smart-case rule), marks the matches in the
//! view, reveals the current one (which stops following) and reports what it found to the bar.
//! Enter and Shift+Enter in the bar ask for the next and previous match; the application moves
//! its current mark and reports again. Escape closes the bar, clears the marks and puts the
//! keyboard back in the lines, where Ctrl+F or the view's Find button opens it again. A real
//! application matches off the UI thread; these few hundred lines are matched in place. The
//! line under the view says what was heard.

use std::rc::Rc;

use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::find_bar::{FindBar, FindBarEvent, FindStep, Found, find_matches};
use gc_templates::log_view::{LogBar, LogMark, LogSource, LogView, LogViewEvent, strip_escapes};

use super::log_view::{ServiceLog, heard};

const LINES: usize = 320;
const QUERY: &str = "orders";
/// The application's cursor: the first match on or after this line becomes current.
const CURSOR_LINE: usize = 150;

/// Every match of `query` in `source`, line by line, as marks: characters of each line without
/// its escapes.
fn search(source: &dyn LogSource, query: &str) -> Vec<LogMark> {
    let mut marks = Vec::new();
    for line in 0..source.len() {
        let text = strip_escapes(&source.line(line).text);
        for range in find_matches(&text, query) {
            let start = text[..range.start].chars().count();
            marks.push(LogMark {
                line,
                start,
                end: start + text[range].chars().count(),
            });
        }
    }
    marks
}

struct MarksDemo {
    log: Entity<LogView>,
    find: Entity<FindBar>,
    source: ServiceLog,
    marks: Vec<LogMark>,
    current: Option<usize>,
    open: bool,
    last: Option<SharedString>,
    _events: [Subscription; 3],
}

impl MarksDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let source = ServiceLog {
            process: 0,
            first: 0,
            len: LINES,
        };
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
        let find = cx.new(|cx| {
            let mut find = FindBar::new(window, cx);
            // The application searches, from the start.
            find.set_found(None, cx);
            find.set_query(QUERY, window, cx);
            find
        });
        let events = [
            cx.subscribe_in(&log, window, Self::on_log_event),
            cx.subscribe_in(&find, window, Self::on_find_event),
            cx.subscribe(&find, Self::on_step),
        ];
        let mut demo = Self {
            log,
            find,
            source,
            marks: Vec::new(),
            current: None,
            open: true,
            last: None,
            _events: events,
        };
        demo.search(QUERY.into(), cx);
        demo
    }

    /// Matches `query`, makes the first match on or after the cursor current and shows it.
    fn search(&mut self, query: SharedString, cx: &mut Context<Self>) {
        self.marks = search(&self.source, &query);
        self.current = (!self.marks.is_empty()).then(|| {
            self.marks
                .iter()
                .position(|mark| mark.line >= CURSOR_LINE)
                .unwrap_or(0)
        });
        self.show(cx);
        self.last = Some(format!("{} matches of {query:?} marked", self.marks.len()).into());
    }

    /// Marks the matches in the view, reveals the current one and reports both to the bar.
    fn show(&mut self, cx: &mut Context<Self>) {
        let found = Found {
            current: self.current,
            total: self.marks.len(),
        };
        let marks = self.marks.clone();
        let revealed = self.current.map(|current| self.marks[current].line);
        self.log.update(cx, |log, cx| {
            log.set_marks(marks, found.current, cx);
            if let Some(line) = revealed {
                log.reveal(line, cx);
            }
        });
        self.find
            .update(cx, |find, cx| find.set_found(Some(found), cx));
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
            let query = self.find.read(cx).query().clone();
            self.find.update(cx, |find, cx| find.focus(window, cx));
            self.search(query, cx);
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
        match event {
            FindBarEvent::QueryChanged { query, .. } => self.search(query.clone(), cx),
            FindBarEvent::Closed => {
                self.open = false;
                self.marks.clear();
                self.current = None;
                self.log.update(cx, |log, cx| {
                    log.set_marks(Vec::new(), None, cx);
                    log.focus(window, cx);
                });
                self.last = Some("Find closed, marks cleared".into());
            }
            // Only a bar that searches a text it was given steps by itself.
            FindBarEvent::Stepped(_) => {}
        }
        cx.notify();
    }

    fn on_step(&mut self, _: Entity<FindBar>, step: &FindStep, cx: &mut Context<Self>) {
        let (Some(current), total) = (self.current, self.marks.len()) else {
            return;
        };
        let next = match step {
            FindStep::Next => (current + 1) % total,
            FindStep::Previous => (current + total - 1) % total,
        };
        self.current = Some(next);
        self.show(cx);
        self.last = Some(format!("{step:?}: line {}", self.marks[next].line + 1).into());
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
