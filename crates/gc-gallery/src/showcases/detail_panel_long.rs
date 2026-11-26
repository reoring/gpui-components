//! The `detail-panel` block with more fields than it holds and values longer than its width: a
//! name longer than the panel, artifacts with digests, tags, a whole JSON payload, and a warning
//! status. The groups scroll under the header; long values wrap. A Rerun action without an icon
//! is an outline button with its label beside the copy and close buttons. Copy a value or press
//! Rerun: the line under the panel says what happened. Close it: this example hides it and
//! offers it again.

use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::detail_panel::{
    Detail, DetailAction, DetailPanel, DetailPanelEvent, DetailStatus, Field, FieldGroup, Tone,
};

fn field(label: &'static str, value: &'static str, tone: Tone, mono: bool) -> Field {
    Field {
        label: label.into(),
        value: value.into(),
        tone,
        mono,
    }
}

#[rustfmt::skip]
fn detail() -> Detail {
    Detail {
        title: "rebuild-search-index-for-archived-documents-with-a-name-longer-than-the-panel".into(),
        subtitle: "Job · search-indexing".into(),
        status: Some(DetailStatus {
            text: "Retrying · attempt 3 of 5, waiting for the index lock".into(),
            tone: Tone::Warning,
        }),
        actions: vec![DetailAction { id: "rerun".into(), label: "Rerun".into(), icon: None }],
        groups: vec![
            FieldGroup {
                title: "Overview".into(),
                fields: vec![
                    field("Queue", "search-indexing", Tone::Neutral, false),
                    field("Steps", "3/6", Tone::Warning, false),
                    field("Status", "Retrying", Tone::Warning, false),
                    field("Attempts", "3", Tone::Warning, false),
                    field("Age", "42s", Tone::Neutral, false),
                    field("Started by", "Schedule/nightly-reindex", Tone::Neutral, false),
                ],
            },
            FieldGroup {
                title: "Artifacts".into(),
                fields: vec![
                    field("index", "registry.example.com/search/index-builder:v3.4.1@sha256:9fd3c5d0e1f2a3b4c5d6e7f8091a2b3c4d5e6f708192a3b4c5d6e7f8091a2b3c", Tone::Neutral, true),
                    field("snapshot", "s3://archive-snapshots/2026-11-25/documents-000042.tar.zst", Tone::Neutral, true),
                    field("Outputs", "index shards 1–12, a manifest, a checksum file", Tone::Neutral, false),
                ],
            },
            FieldGroup {
                title: "Tags".into(),
                fields: vec![
                    field("team", "search", Tone::Neutral, true),
                    field("cost-centre", "platform-4211", Tone::Neutral, true),
                    field("schedule", "nightly", Tone::Neutral, true),
                    field("dataset", "archived-documents", Tone::Neutral, true),
                    field("revision", "index-builder-7d9c8b6f54", Tone::Neutral, true),
                ],
            },
            FieldGroup {
                title: "Payload".into(),
                fields: vec![
                    field("Format", "application/json", Tone::Neutral, true),
                    field("Body", "{\"dataset\":\"archived-documents\",\"since\":\"2019-01-01\",\"shards\":12,\"analyzers\":[\"standard\",\"folding\"],\"options\":{\"refresh\":false,\"replicas\":1,\"timeoutSeconds\":3600}}", Tone::Muted, true),
                ],
            },
            FieldGroup {
                title: "Execution".into(),
                fields: vec![
                    field("Worker", "", Tone::Neutral, false),
                    field("Address", "", Tone::Neutral, true),
                    field("Priority", "Low", Tone::Neutral, false),
                    field("Waiting on", "The index lock is held by job rebuild-search-index-for-recent-documents, which started 12 minutes ago and has not reported progress for 4 minutes.", Tone::Warning, false),
                ],
            },
        ],
    }
}

struct DetailPanelLong {
    panel: Entity<DetailPanel>,
    open: bool,
    last: Option<SharedString>,
    _events: Subscription,
}

impl DetailPanelLong {
    fn new(cx: &mut Context<Self>) -> Self {
        let panel = cx.new(|cx| DetailPanel::new(detail(), cx));
        let _events = cx.subscribe(&panel, |this, _, event: &DetailPanelEvent, cx| {
            match event {
                DetailPanelEvent::CloseRequested => {
                    this.open = false;
                    this.last = None;
                }
                DetailPanelEvent::Copied { label, .. } => {
                    this.last = Some(format!("Copied {label}").into());
                }
                DetailPanelEvent::Action(id) => {
                    this.last = Some(format!("Action {id}").into());
                }
            }
            cx.notify();
        });
        Self {
            panel,
            open: true,
            last: None,
            _events,
        }
    }
}

impl Render for DetailPanelLong {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let region = div()
            .flex_1()
            .min_h_0()
            .border_1()
            .border_color(theme.border)
            .overflow_hidden();
        let region = if self.open {
            region.child(self.panel.clone())
        } else {
            region.flex().items_center().justify_center().child(
                Button::new("show-details")
                    .outline()
                    .small()
                    .label("Show details")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open = true;
                        cx.notify();
                    })),
            )
        };
        stage(cx).child(
            v_flex().size_full().gap_2().child(region).child(
                div()
                    .h_4()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .children(self.last.clone()),
            ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(DetailPanelLong::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "detail-panel-long",
        title: "Detail panel, many fields and long values",
        subject: Subject::Template("detail-panel"),
        size: (420, 720),
        source: include_str!("detail_panel_long.rs"),
        build,
    }
}
