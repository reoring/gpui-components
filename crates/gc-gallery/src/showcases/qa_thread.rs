//! The `qa-thread` template in a scrolling column: a reviewer was asked about a configuration
//! change four times. The three earlier exchanges are folded to a row each (the second one got
//! no answer); the newest is open, its answer read as the page's text with its sources and how
//! it was made folded under it, and the field is ready to ask again.
//!
//! The fixture is shared by `qa-thread-working` and `qa-thread-sources`. Asking in the demo adds
//! an exchange that stays at work, as a real application's would until the answer came.

use gc_showcase::gpui_kit::component::scroll::ScrollableElement as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::qa_thread::{
    Answer, Exchange, Outcome, Process, QaThread, QaThreadEvent, Source, Step, StepMark,
};

pub(super) const HEADING: &str = "Asked the reviewer · 4 of 6";
/// What the field says while the reviewer is answering.
pub(super) const ANSWERING: &str = "The reviewer is answering; you can ask again when it is done.";

const TIMEOUT_ANSWER: &str = "Raising `request_timeout` to `120s` is not wrong on its own. I \
flagged it because of what it does together with the retry change in the same diff.

With `max_retries = 5` and the new timeout, one slow request can hold a gateway worker for up to \
**ten minutes** before it gives up. The pool has 32 workers, so a few dozen slow upstream calls \
are enough to stop the gateway from taking new requests.

Three things would make the change safe:

- keep `request_timeout = \"120s\"` for the `/exports` route only, where long calls are \
expected, and leave the default at `30s`;
- cap the total time with `retry_budget = \"150s\"`, so retries stop once the budget is spent;
- alert on `gateway_inflight_requests` above 24, which the dashboards already record.

The upstream latency you mention is real: the p99 for `/exports` was 94 seconds last week, while \
every other route stayed under 4 seconds.

If you need the longer timeout everywhere, say so in the change description and I will look at \
the pool size instead.";

fn step(
    id: &str,
    mark: StepMark,
    name: &str,
    line: &str,
    note: Option<&str>,
    live: Option<&str>,
) -> Step {
    Step {
        id: id.into(),
        mark,
        name: name.into(),
        line: line.into(),
        note: note.map(SharedString::from),
        live: live.map(SharedString::from),
        opens: true,
    }
}

fn source(label: &str, text: &str, evidence: &str) -> Source {
    Source {
        label: Some(label.into()),
        text: text.into(),
        evidence: Some(evidence.into()),
    }
}

/// The three exchanges before the newest: answered, unanswered, answered.
pub(super) fn earlier() -> Vec<Exchange> {
    vec![
        Exchange {
            id: 1,
            asked: "Which services read request_timeout from gateway.toml?".into(),
            asked_at: "10:02".into(),
            outcome: Outcome::Answered(Answer {
                by: "Reviewer".into(),
                at: "10:05".into(),
                text: "Only the gateway itself. `exports` and `billing` have their own \
                       `client_timeout` and ignore this file."
                    .into(),
                sources: Vec::new(),
                process: None,
            }),
        },
        Exchange {
            id: 2,
            asked: "Can you check whether the retry change breaks the idempotency guarantee \
                    of the billing endpoints?"
                .into(),
            asked_at: "10:09".into(),
            outcome: Outcome::Unanswered {
                reason: "No answer: the billing worker stopped after 10 minutes without a \
                         result. The other two found nothing that touches idempotency keys."
                    .into(),
                steps: vec![
                    step(
                        "config",
                        StepMark::Done,
                        "Config reader",
                        "No billing route sets its own retry policy",
                        Some("Find the retry settings that apply to /billing"),
                        None,
                    ),
                    step(
                        "code",
                        StepMark::Done,
                        "Code tracer",
                        "Idempotency keys are checked before the retry loop, not inside it",
                        Some("Find where idempotency keys are checked"),
                        None,
                    ),
                    step(
                        "billing",
                        StepMark::Failed,
                        "Billing tests",
                        "Stopped after 10 min: the billing test suite did not start",
                        Some("Run the duplicate-charge tests with max_retries = 5"),
                        Some("error: database billing_test is not reachable on port 5433"),
                    ),
                ],
            },
        },
        Exchange {
            id: 3,
            asked: "Does anything else override the timeout in staging?".into(),
            asked_at: "10:15".into(),
            outcome: Outcome::Answered(Answer {
                by: "Reviewer".into(),
                at: "10:17".into(),
                text: "Yes: `deploy/staging/gateway.env` sets `GATEWAY_REQUEST_TIMEOUT=45s`, \
                       which wins over the file."
                    .into(),
                sources: Vec::new(),
                process: None,
            }),
        },
    ]
}

/// The newest exchange: why the timeout was flagged, with three sources and three steps.
pub(super) fn newest() -> Exchange {
    Exchange {
        id: 4,
        asked: "Why did you flag raising the timeout to 120 seconds? The upstream calls do take \
                that long sometimes."
            .into(),
        asked_at: "10:31".into(),
        outcome: Outcome::Answered(Answer {
            by: "Reviewer".into(),
            at: "10:34".into(),
            text: TIMEOUT_ANSWER.into(),
            sources: vec![
                source(
                    "[1]",
                    "The retry loop waits the full timeout on every attempt; there is no \
                     overall deadline.",
                    "services/gateway/src/retry.rs:48  for attempt in 0..=config.max_retries { \
                     match timeout(config.request_timeout, send(&request)).await { Ok(response) \
                     => return response, Err(_) => backoff(attempt).await } }",
                ),
                source(
                    "[2]",
                    "The worker pool is fixed at 32, and a request waits for a free worker.",
                    "config/gateway.toml:12  [worker_pool] size = 32  # fixed; queued requests \
                     wait up to queue_timeout = \"5s\" and are then refused with 503 Service \
                     Unavailable",
                ),
                source(
                    "[3]",
                    "Last week's latency by route, from the metrics the gateway records.",
                    "gateway_request_duration_seconds{quantile=\"0.99\"} over 7d: /exports \
                     94.2s, /search 3.8s, /orders 1.2s, /auth 0.4s; every other route under 0.3s",
                ),
            ],
            process: Some(Process {
                summary: "How this was answered · 3 workers · 2 min 40 s".into(),
                steps: vec![
                    step(
                        "config",
                        StepMark::Done,
                        "Config reader",
                        "Read config/gateway.toml and the two overrides under deploy/",
                        Some("Find every setting that bounds a request"),
                        None,
                    ),
                    step(
                        "code",
                        StepMark::Done,
                        "Code tracer",
                        "Traced request_timeout and max_retries through services/gateway",
                        Some("Find where the timeout and the retries are applied"),
                        None,
                    ),
                    step(
                        "metrics",
                        StepMark::Done,
                        "Metrics",
                        "Pulled p99 latency by route for the last 7 days",
                        Some("Is the upstream really that slow?"),
                        None,
                    ),
                ],
            }),
        }),
    }
}

/// A just-asked exchange, at work, as the demo adds it.
fn asked(id: u64, text: SharedString) -> Exchange {
    Exchange {
        id,
        asked: text,
        asked_at: "10:40".into(),
        outcome: Outcome::Working {
            line: "Reading the question · 0 of 3 workers done".into(),
            steps: vec![
                step(
                    "config",
                    StepMark::Working,
                    "Config reader",
                    "Starting",
                    None,
                    None,
                ),
                step(
                    "code",
                    StepMark::Waiting,
                    "Code tracer",
                    "Waiting",
                    None,
                    None,
                ),
                step(
                    "metrics",
                    StepMark::Waiting,
                    "Metrics",
                    "Waiting",
                    None,
                    None,
                ),
            ],
        },
    }
}

/// The thread in a column that scrolls, answering the thread's events as a demo.
pub(super) struct QaThreadDemo {
    thread: Entity<QaThread>,
    exchanges: Vec<Exchange>,
    _events: Subscription,
}

impl QaThreadDemo {
    /// `setup` sets the thread's state after its heading and `exchanges`.
    pub(super) fn new(
        exchanges: Vec<Exchange>,
        setup: impl FnOnce(&mut QaThread, &mut Window, &mut Context<QaThread>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let thread = cx.new(|cx| {
            let mut thread = QaThread::new(window, cx);
            thread.set_heading(Some(HEADING.into()), cx);
            thread.set_exchanges(exchanges.clone(), cx);
            setup(&mut thread, window, cx);
            thread
        });
        let _events = cx.subscribe(&thread, |this: &mut Self, thread, event, cx| {
            match event {
                // A real application sends the question and replaces the exchange as the
                // answer comes.
                QaThreadEvent::Asked(text) => {
                    let id = this.exchanges.last().map_or(1, |last| last.id + 1);
                    this.exchanges.push(asked(id, text.clone()));
                    let exchanges = this.exchanges.clone();
                    thread.update(cx, |thread, cx| {
                        thread.set_exchanges(exchanges, cx);
                        thread.set_inert(Some(ANSWERING.into()), cx);
                    });
                }
                // A real application opens the worker's session.
                QaThreadEvent::StepActivated { .. } => {}
                QaThreadEvent::ErrorDismissed => {}
            }
        });
        Self {
            thread,
            exchanges,
            _events,
        }
    }
}

impl Render for QaThreadDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).p_0().child(
            div()
                .id("qa-thread-column")
                .size_full()
                .overflow_y_scrollbar()
                .px_6()
                .py_5()
                .child(self.thread.clone()),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let mut exchanges = earlier();
    exchanges.push(newest());
    cx.new(|cx| QaThreadDemo::new(exchanges, |_, _, _| {}, window, cx))
        .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "qa-thread",
        title: "Q&A thread",
        subject: Subject::Template("qa-thread"),
        size: (480, 1180),
        source: include_str!("qa_thread.rs"),
        build,
    }
}
