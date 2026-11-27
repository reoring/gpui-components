//! The `qa-thread` template as a person reads it: the exchange that got no answer is opened
//! above (its reason in the warning colour, the failed worker in the danger colour), and the
//! newest answer has its sources and how it was made open under it, each source with the
//! evidence behind it.

use gc_showcase::gpui_kit::{AnyView, App, AppContext as _, Window};
use gc_showcase::{Showcase, Subject};

use super::qa_thread::{QaThreadDemo, earlier, newest};

/// The exchange without an answer, and the newest one.
const UNANSWERED: u64 = 2;
const NEWEST: u64 = 4;

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let mut exchanges = earlier();
    exchanges.push(newest());
    cx.new(|cx| {
        QaThreadDemo::new(
            exchanges,
            |thread, _, cx| {
                thread.set_exchange_open(UNANSWERED, true, cx);
                thread.set_sources_open(NEWEST, true, cx);
                thread.set_process_open(NEWEST, true, cx);
            },
            window,
            cx,
        )
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "qa-thread-sources",
        title: "Q&A thread, sources open",
        subject: Subject::Template("qa-thread"),
        size: (480, 2300),
        source: include_str!("qa_thread_sources.rs"),
        build,
    }
}
