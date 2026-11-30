//! The `detail-panel` block when the object behind the selected row cannot be read (the person
//! may list jobs but not read one): one notice under the header says so, in the danger tone,
//! and the row's facts stay, because the list already had them. Nothing below them is
//! pretended. Every control answers on the line under the panel; close it and this example
//! offers it again.

use gc_showcase::gpui_kit::{AnyView, App, AppContext as _, Window};
use gc_showcase::{Showcase, Subject};
use gc_templates::detail_panel::{
    Body, Detail, DetailAction, DetailNotice, DetailStatus, Field, Group, Tone, ToneMark,
};

use super::detail_panel::{DetailPanelDemo, PANEL_WIDTH};

fn field(label: &'static str, value: &'static str) -> Field {
    Field {
        label: label.into(),
        value: value.into(),
        ..Field::default()
    }
}

fn detail() -> Detail {
    Detail {
        title: "payroll-close-28417800-m2k9d".into(),
        subtitle: "Job · finance · 5h".into(),
        status: Some(DetailStatus {
            text: "Failed".into(),
            tone: Tone::Critical,
        }),
        notice: Some(DetailNotice {
            text: "This job cannot be read: the role finance-viewer may list jobs, not read them."
                .into(),
            tone: Tone::Critical,
        }),
        actions: vec![DetailAction {
            id: "open".into(),
            label: "Open".into(),
            icon: None,
            disabled: None,
            destructive: false,
        }],
        groups: vec![Group {
            body: Body::Fields(vec![
                field("Steps", "1/4"),
                Field {
                    note: "(5h ago)".into(),
                    tone: Tone::Critical,
                    mark: ToneMark::Text,
                    ..field("Attempts", "12")
                },
                field("Worker", "worker-us-east-1"),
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
        id: "detail-panel-unreadable",
        title: "Detail panel, the object cannot be read",
        subject: Subject::Template("detail-panel"),
        size: (PANEL_WIDTH + 48, 520),
        source: include_str!("detail_panel_unreadable.rs"),
        build,
    }
}
