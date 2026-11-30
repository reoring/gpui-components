//! The `detail-panel` block with commands: what can be started on the selected job, as worded
//! buttons under the status line that wrap onto a second line when the panel is narrow. Logs
//! and Rerun carry an icon before their word; Console is disabled and says why in its tooltip,
//! and pressing it reports nothing. The title row has a Pin action drawn as an icon alone and
//! Open with its word. The job's steps are items without a tone or a text (each step's image
//! beside its name), its checks items with both. Every control answers on the line under the
//! panel; close it and this example offers it again.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::{AnyView, App, AppContext as _, SharedString, Window};
use gc_showcase::{Showcase, Subject};
use gc_templates::detail_panel::{
    Body, Detail, DetailAction, DetailStatus, Field, Group, Item, Tone,
};

use super::detail_panel::{DetailPanelDemo, PANEL_WIDTH};

fn action(
    id: &'static str,
    icon: Option<IconName>,
    disabled: Option<&'static str>,
) -> DetailAction {
    let mut label = id.to_owned();
    label[..1].make_ascii_uppercase();
    DetailAction {
        id: id.into(),
        label: label.into(),
        icon,
        disabled: disabled.map(SharedString::from),
        destructive: false,
    }
}

fn field(label: &'static str, value: &'static str) -> Field {
    Field {
        label: label.into(),
        value: value.into(),
        ..Field::default()
    }
}

fn step(name: &'static str, image: &'static str) -> Item {
    Item {
        title: name.into(),
        aside: image.into(),
        ..Item::default()
    }
}

fn detail() -> Detail {
    Detail {
        title: "invoice-export-6d8c9f7b5d-q8m7r".into(),
        subtitle: "Job · billing · 2d4h".into(),
        status: Some(DetailStatus {
            text: "Running · step 2 of 3".into(),
            tone: Tone::Positive,
        }),
        actions: vec![
            action("pin", Some(IconName::Star), None),
            action("open", None, None),
        ],
        commands: vec![
            action("logs", Some(IconName::FileText), None),
            action(
                "console",
                Some(IconName::SquareTerminal),
                Some("The worker of this job does not accept consoles"),
            ),
            action("rerun", Some(IconName::RotateCw), None),
            action("cancel", None, None),
        ],
        groups: vec![
            Group {
                body: Body::Fields(vec![
                    field("Steps", "2/3"),
                    field("Worker", "worker-eu-west-3"),
                ]),
                ..Group::default()
            },
            Group {
                title: "Steps".into(),
                count: Some(3),
                body: Body::Items(vec![
                    step("fetch", "alpine:3.20"),
                    step("render", "registry.example.com/billing/renderer:v2.8.0"),
                    step("upload", "registry.example.com/tools/uploader:v1.4.2"),
                ]),
                more: None,
            },
            Group {
                title: "Checks".into(),
                count: Some(2),
                body: Body::Items(vec![
                    Item {
                        tone: Tone::Positive,
                        title: "Rendered".into(),
                        aside: "PdfReady".into(),
                        note: "1m".into(),
                        text: "412 invoices rendered".into(),
                    },
                    Item {
                        tone: Tone::Muted,
                        title: "Uploaded".into(),
                        aside: "NotStarted".into(),
                        note: "2d4h".into(),
                        text: SharedString::default(),
                    },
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
        id: "detail-panel-commands",
        title: "Detail panel, commands",
        subject: Subject::Template("detail-panel"),
        size: (PANEL_WIDTH + 48, 600),
        source: include_str!("detail_panel_commands.rs"),
        build,
    }
}
