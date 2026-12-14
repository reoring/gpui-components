//! The `detail-panel` block with more than it holds and values longer than its width: a name
//! longer than the panel, a long warning status, artifacts with digests in the mono font, a
//! whole JSON payload, values without a value, an event whose message folds after three lines
//! until its Show more (Show less folds it again) and labels with one chip too long to show
//! whole (its start, and all of it in its tooltip). The groups scroll under the header; long
//! values and the status wrap. Rerun is an action without an icon: a button with its word beside
//! the copy and close buttons. Every control answers on the line under the panel; close it and
//! this example offers it again.

use gc_showcase::gpui_kit::{AnyView, App, AppContext as _, Window};
use gc_showcase::{Showcase, Subject};
use gc_templates::detail_panel::{
    Body, Detail, DetailAction, DetailStatus, Field, Group, Item, Tone, ToneMark,
};

use super::detail_panel::{DetailPanelDemo, PANEL_WIDTH};

fn field(label: &'static str, value: &'static str, mono: bool) -> Field {
    Field {
        label: label.into(),
        value: value.into(),
        mono,
        ..Field::default()
    }
}

#[rustfmt::skip]
fn detail() -> Detail {
    Detail {
        title: "rebuild-search-index-for-archived-documents-with-a-name-longer-than-the-panel".into(),
        subtitle: "Job · search-indexing · 42s".into(),
        status: Some(DetailStatus {
            text: "Retrying · attempt 3 of 5, waiting for the index lock".into(),
            tone: Tone::Warning,
        }),
        actions: vec![DetailAction { id: "rerun".into(), label: "Rerun".into(), icon: None, disabled: None, destructive: false }],
        groups: vec![
            Group {
                body: Body::Fields(vec![
                    Field { note: "(12s ago)".into(), tone: Tone::Warning, mark: ToneMark::Text, ..field("Attempts", "3", false) },
                    Field { tone: Tone::Warning, ..field("Steps", "3/6", false) },
                    field("Started by", "Schedule/nightly-reindex", false),
                    field("Worker", "", false),
                    field("Address", "", true),
                    Field { tone: Tone::Warning, ..field("Waiting on", "The index lock is held by job rebuild-search-index-for-recent-documents, which started 12 minutes ago and has not reported progress for 4 minutes.", false) },
                ]),
                ..Group::default()
            },
            Group {
                title: "Artifacts".into(),
                count: Some(3),
                body: Body::Fields(vec![
                    field("index", "registry.example.com/search/index-builder:v3.4.1@sha256:9fd3c5d0e1f2a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c", true),
                    field("snapshot", "s3://archive-snapshots/2026-11-25/documents-000042.tar.zst", true),
                    field("Outputs", "index shards 1–12, a manifest, a checksum file", false),
                ]),
                more: None,
            },
            Group {
                title: "Payload".into(),
                count: None,
                body: Body::Fields(vec![
                    field("Format", "application/json", true),
                    Field { tone: Tone::Muted, ..field("Body", "{\"dataset\":\"archived-documents\",\"since\":\"2019-01-01\",\"shards\":12,\"analyzers\":[\"standard\",\"folding\"],\"options\":{\"refresh\":false,\"replicas\":1,\"timeoutSeconds\":3600}}", true) },
                ]),
                more: None,
            },
            Group {
                title: "Events".into(),
                count: Some(31),
                body: Body::Items(vec![
                    Item {
                        tone: Tone::Warning,
                        title: "LockWaitTimeoutWhileAcquiringTheIndexWriterLock".into(),
                        aside: "attempt 3".into(),
                        note: "12s".into(),
                        text: "The index writer lock could not be acquired within 30 seconds because job rebuild-search-index-for-recent-documents holds it; the step will be retried with a back-off of 60 seconds, after which the job fails when the lock is still held and no progress has been reported by the holder for more than ten minutes.".into(),
                    },
                    Item { tone: Tone::Neutral, title: "Started".into(), aside: String::new().into(), note: "42s".into(), text: "Step 3 of 6 started".into() },
                ]),
                more: Some("All 31 events".into()),
            },
            Group {
                title: "Labels".into(),
                count: Some(4),
                body: Body::Chips(vec![
                    "team=search".into(),
                    "cost-centre=platform-4211".into(),
                    "dataset=archived-documents".into(),
                    "index.example.com/rebuild-reason=schema-change-adds-folding-analyzer-to-every-text-field".into(),
                ]),
                more: None,
            },
        ],
        ..Detail::default()
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| DetailPanelDemo::new(detail(), cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "detail-panel-long",
        title: "Detail panel, many fields and long values",
        subject: Subject::Template("detail-panel"),
        size: (PANEL_WIDTH + 48, 760),
        source: include_str!("detail_panel_long.rs"),
        build,
    }
}
