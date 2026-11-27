//! The `qa-thread` template while the newest question is being answered: the four earlier
//! exchanges are folded, the newest says where it is, one worker is done, one is working with
//! the line it is on now, one waits; the field is inert and says why beside Send.

use gc_showcase::gpui_kit::{AnyView, App, AppContext as _, SharedString, Window};
use gc_showcase::{Showcase, Subject};
use gc_templates::qa_thread::{Exchange, Outcome, Step, StepMark};

use super::qa_thread::{ANSWERING, QaThreadDemo, earlier, newest};

fn step(id: &str, mark: StepMark, name: &str, line: &str, note: &str) -> Step {
    Step {
        id: id.into(),
        mark,
        name: name.into(),
        line: line.into(),
        note: Some(note.into()),
        live: None,
        opens: mark != StepMark::Waiting,
    }
}

/// The follow-up question, two minutes into its answer.
fn working() -> Exchange {
    Exchange {
        id: 5,
        asked: "Would a retry budget of 150 seconds still let the nightly export finish? It \
                runs about 40 calls to /exports in a row."
            .into(),
        asked_at: "10:38".into(),
        outcome: Outcome::Working {
            line: "1 of 3 workers done · 1 min 12 s".into(),
            steps: vec![
                step(
                    "config",
                    StepMark::Done,
                    "Config reader",
                    "retry_budget is not read anywhere yet; it would be a new setting",
                    "Find where a retry budget would be read",
                ),
                Step {
                    live: Some(SharedString::from(
                        "services/exports/src/client.rs:212  let deadline = Instant::now() + \
                         config.export_deadline;",
                    )),
                    ..step(
                        "code",
                        StepMark::Working,
                        "Code tracer",
                        "Reading the export client to see how it calls the gateway",
                        "Does the export retry on its own, on top of the gateway?",
                    )
                },
                step(
                    "metrics",
                    StepMark::Waiting,
                    "Metrics",
                    "Waits for the code tracer's list of export calls",
                    "How long did last week's nightly exports take, call by call?",
                ),
            ],
        },
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let mut exchanges = earlier();
    exchanges.push(newest());
    exchanges.push(working());
    cx.new(|cx| {
        QaThreadDemo::new(
            exchanges,
            |thread, _, cx| {
                thread.set_heading(Some("Asked the reviewer · 5 of 6".into()), cx);
                thread.set_inert(Some(ANSWERING.into()), cx);
            },
            window,
            cx,
        )
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "qa-thread-working",
        title: "Q&A thread, being answered",
        subject: Subject::Template("qa-thread"),
        size: (480, 780),
        source: include_str!("qa_thread_working.rs"),
        build,
    }
}
