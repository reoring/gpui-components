//! The `detail-panel` block for a retrying export job, 380 px wide as the side region of a
//! window, filled the way an application fills it from the job's row and the job itself: name,
//! kind, queue and age in the header with a warning status line and an Open button; then the
//! row's other facts without a heading (a count with its note, the worker's address in the mono
//! font, the schedule that started it as a link), the job's checks (the failing one with its
//! reason, age and message, the passed ones on one closing line), its latest events with a link
//! to all of them, and its labels as chips that copy themselves.
//!
//! Every control answers on the line under the panel: Open, the link, All 7 events, a chip, a
//! copy button (it shows while the pointer is over its value, or while the keyboard is in the
//! panel). Close it (the button, or Escape): this example hides it and offers it again.

use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::detail_panel::{
    Body, Detail, DetailAction, DetailPanel, DetailPanelEvent, DetailStatus, Field, Group, Item,
    Tone, ToneMark,
};

/// The width of the side region the showcases give the panel, its frame included.
pub(crate) const PANEL_WIDTH: u32 = 382;

fn field(label: &'static str, value: &'static str) -> Field {
    Field {
        label: label.into(),
        value: value.into(),
        ..Field::default()
    }
}

fn item(tone: Tone, title: &'static str, aside: &'static str, note: &'static str) -> Item {
    Item {
        tone,
        title: title.into(),
        aside: aside.into(),
        note: note.into(),
        text: SharedString::default(),
    }
}

fn detail() -> Detail {
    Detail {
        title: "invoice-export-6d8c9f7b5d-q8m7r".into(),
        subtitle: "Job · billing · 2d4h".into(),
        status: Some(DetailStatus {
            text: "Retrying".into(),
            tone: Tone::Warning,
        }),
        actions: vec![DetailAction {
            id: "open".into(),
            label: "Open".into(),
            icon: None,
            disabled: None,
            destructive: false,
        }],
        groups: vec![
            Group {
                body: Body::Fields(vec![
                    field("Steps", "2/3"),
                    Field {
                        note: "(5m ago)".into(),
                        tone: Tone::Warning,
                        mark: ToneMark::Text,
                        ..field("Attempts", "4")
                    },
                    field("Worker", "worker-eu-west-3"),
                    Field {
                        mono: true,
                        ..field("Address", "10.24.1.12")
                    },
                    Field {
                        link: true,
                        ..field("Started by", "Schedule nightly-export")
                    },
                ]),
                ..Group::default()
            },
            Group {
                title: "Checks".into(),
                count: Some(4),
                body: Body::Items(vec![
                    Item {
                        text: "upload to s3://billing-exports refused: the bucket policy denies \
                               PutObject for this worker's role"
                            .into(),
                        ..item(Tone::Critical, "Uploaded", "AccessDenied", "5m")
                    },
                    item(Tone::Warning, "Complete", "StepsPending", "2d4h"),
                    item(Tone::Positive, "2 passed", "Queued · Started", ""),
                ]),
                more: None,
            },
            Group {
                title: "Events".into(),
                count: Some(7),
                body: Body::Items(vec![
                    Item {
                        text: "Back-off retrying the upload step".into(),
                        ..item(Tone::Warning, "BackOff", "", "5m")
                    },
                    Item {
                        text: "Step 2 of 3 started on worker-eu-west-3".into(),
                        ..item(Tone::Neutral, "Started", "", "2d")
                    },
                    Item {
                        text: "Assigned to worker-eu-west-3".into(),
                        ..item(Tone::Neutral, "Scheduled", "", "2d")
                    },
                ]),
                more: Some("All 7 events".into()),
            },
            Group {
                title: "Labels".into(),
                count: Some(3),
                body: Body::Chips(vec![
                    "team=billing".into(),
                    "schedule=nightly".into(),
                    "export-template-hash=7d9c5b".into(),
                ]),
                more: None,
            },
        ],
        ..Detail::default()
    }
}

/// A side region holding a panel, and the line under it saying what the panel reported. The
/// other `detail-panel` showcases use it with their own [`Detail`].
pub(crate) struct DetailPanelDemo {
    panel: Entity<DetailPanel>,
    detail: Detail,
    open: bool,
    last: Option<SharedString>,
    _events: Subscription,
}

impl DetailPanelDemo {
    pub(crate) fn new(detail: Detail, cx: &mut Context<Self>) -> Self {
        let panel = cx.new(|cx| DetailPanel::new(detail.clone(), cx));
        let _events = cx.subscribe(&panel, |this, _, event: &DetailPanelEvent, cx| {
            if matches!(event, DetailPanelEvent::CloseRequested) {
                this.open = false;
                this.last = None;
            } else {
                this.last = Some(this.heard(event));
            }
            cx.notify();
        });
        Self {
            panel,
            detail,
            open: true,
            last: None,
            _events,
        }
    }

    /// What the line under the panel says for `event`, in the words the panel showed.
    fn heard(&self, event: &DetailPanelEvent) -> SharedString {
        let group = |g: usize| self.detail.groups.get(g);
        match event {
            DetailPanelEvent::CloseRequested => "Closed".into(),
            DetailPanelEvent::Action(id) => format!("Action {id}").into(),
            DetailPanelEvent::Copied { label, value } => format!("Copied {label}: {value}").into(),
            DetailPanelEvent::LinkActivated { group: g, field } => {
                let value = group(*g)
                    .and_then(|group| match &group.body {
                        Body::Fields(fields) => fields.get(*field),
                        Body::Items(_) | Body::Chips(_) => None,
                    })
                    .map(|field| field.value.clone())
                    .unwrap_or_default();
                format!("Open {value}").into()
            }
            DetailPanelEvent::MoreActivated { group: g } => {
                let more = group(*g)
                    .and_then(|group| group.more.clone())
                    .unwrap_or_default();
                format!("Open {more}").into()
            }
        }
    }
}

impl Render for DetailPanelDemo {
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
                    .truncate()
                    .children(self.last.clone()),
            ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| DetailPanelDemo::new(detail(), cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "detail-panel",
        title: "Detail panel",
        subject: Subject::Template("detail-panel"),
        // The stage's padding on both sides around the side region.
        size: (PANEL_WIDTH + 48, 800),
        source: include_str!("detail_panel.rs"),
        build,
    }
}
