//! The `detail-panel` block for a running job, as an application fills it from the job's row:
//! name, kind and queue, a positive status line, an Open action (an icon button with a tooltip,
//! beside the copy and close buttons), and the row's columns in two groups, the address in the
//! mono font, the status with its dot and a field without a value. Framed like the side region
//! of a window. Press Open or copy a value (its button shows while the pointer is over its row):
//! the line under the panel says what happened. Close it (the button, or Escape): this example
//! hides it and offers it again.

use gc_showcase::gpui_kit::assets::IconName;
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

fn detail() -> Detail {
    Detail {
        title: "invoice-export-6d8c9f7b5d-q8m7r".into(),
        subtitle: "Job · billing".into(),
        status: Some(DetailStatus {
            text: "Running · step 2 of 3".into(),
            tone: Tone::Positive,
        }),
        actions: vec![DetailAction {
            id: "open".into(),
            label: "Open".into(),
            icon: Some(IconName::ExternalLink),
        }],
        groups: vec![
            FieldGroup {
                title: "Overview".into(),
                fields: vec![
                    field("Queue", "billing", Tone::Neutral, false),
                    field("Steps", "2/3", Tone::Neutral, false),
                    field("Status", "Running", Tone::Positive, false),
                    field("Attempts", "1", Tone::Neutral, false),
                    field("Age", "2d4h", Tone::Neutral, false),
                ],
            },
            FieldGroup {
                title: "Execution".into(),
                fields: vec![
                    field("Worker", "worker-eu-west-3", Tone::Neutral, false),
                    field("Address", "10.24.1.12", Tone::Neutral, true),
                    field("Priority", "Normal", Tone::Neutral, false),
                    field("Retried by", "", Tone::Neutral, false),
                ],
            },
        ],
    }
}

struct DetailPanelDemo {
    panel: Entity<DetailPanel>,
    open: bool,
    last: Option<SharedString>,
    _events: Subscription,
}

impl DetailPanelDemo {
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
                    .children(self.last.clone()),
            ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(DetailPanelDemo::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "detail-panel",
        title: "Detail panel",
        subject: Subject::Template("detail-panel"),
        size: (420, 720),
        source: include_str!("detail_panel.rs"),
        build,
    }
}
