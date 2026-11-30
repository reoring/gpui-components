//! The `detail-panel` block for a node, with destructive commands: Cordon, then Drain drawn as
//! destructive and pressable, then Reboot drawn as destructive and disabled, saying why in its
//! tooltip. The title row has Pin, a ghost icon, and Delete, a destructive icon. The panel keeps
//! the order it is given: nothing destructive is moved or set apart. Every control answers on
//! the line under the panel; Reboot reports nothing.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::{AnyView, App, AppContext as _, Window};
use gc_showcase::{Showcase, Subject};
use gc_templates::detail_panel::{Body, Detail, DetailAction, DetailStatus, Field, Group, Tone};

use super::detail_panel::{DetailPanelDemo, PANEL_WIDTH};

fn action(id: &'static str, label: &'static str, icon: Option<IconName>) -> DetailAction {
    DetailAction {
        id: id.into(),
        label: label.into(),
        icon,
        disabled: None,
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

fn detail() -> Detail {
    Detail {
        title: "worker-eu-west-3".into(),
        subtitle: "Node · 41d".into(),
        status: Some(DetailStatus {
            text: "Ready · 23 pods".into(),
            tone: Tone::Positive,
        }),
        actions: vec![
            action("pin", "Pin", Some(IconName::Star)),
            DetailAction {
                destructive: true,
                ..action("delete", "Delete", Some(IconName::Delete))
            },
        ],
        commands: vec![
            action("cordon", "Cordon", None),
            DetailAction {
                destructive: true,
                ..action("drain", "Drain", None)
            },
            DetailAction {
                destructive: true,
                disabled: Some("This node's provider does not allow a reboot.".into()),
                ..action("reboot", "Reboot", Some(IconName::RotateCw))
            },
        ],
        groups: vec![Group {
            body: Body::Fields(vec![
                field("Pods", "23 of 110"),
                field("Kubelet", "v1.31.2"),
                field("Zone", "eu-west-3a"),
            ]),
            ..Group::default()
        }],
        ..Detail::default()
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| DetailPanelDemo::new(detail(), cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "detail-panel-destructive",
        title: "Detail panel, destructive commands",
        subject: Subject::Template("detail-panel"),
        size: (PANEL_WIDTH + 48, 360),
        source: include_str!("detail_panel_destructive.rs"),
        build,
    }
}
