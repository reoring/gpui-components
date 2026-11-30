//! The `detail-panel` block the moment a row is selected, before the object behind it has been
//! read: the header and the row's facts are there at once and stay in place, and one quiet
//! placeholder line under them says that more is coming (the job's checks, events and labels).
//! The application replaces the detail with [`DetailPanel::set_detail`] when they arrive. Every
//! control answers on the line under the panel; close it and this example offers it again.
//!
//! [`DetailPanel::set_detail`]: gc_templates::detail_panel::DetailPanel::set_detail

use gc_showcase::gpui_kit::{AnyView, App, AppContext as _, Window};
use gc_showcase::{Showcase, Subject};
use gc_templates::detail_panel::{
    Body, Detail, DetailAction, DetailStatus, Field, Group, Tone, ToneMark,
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
        title: "report-digest-28417920-hz6vd".into(),
        subtitle: "Job · reports · 8s".into(),
        status: Some(DetailStatus {
            text: "Queued".into(),
            tone: Tone::Warning,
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
                field("Steps", "0/2"),
                Field {
                    mark: ToneMark::Text,
                    ..field("Attempts", "0")
                },
                field("Worker", ""),
                Field {
                    link: true,
                    ..field("Started by", "Schedule hourly-digest")
                },
            ]),
            ..Group::default()
        }],
        pending: true,
        ..Detail::default()
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| DetailPanelDemo::new(detail(), cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "detail-panel-pending",
        title: "Detail panel, the object not read yet",
        subject: Subject::Template("detail-panel"),
        size: (PANEL_WIDTH + 48, 520),
        source: include_str!("detail_panel_pending.rs"),
        build,
    }
}
