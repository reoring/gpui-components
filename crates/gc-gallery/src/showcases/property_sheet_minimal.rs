//! The `property-sheet` block at its smallest: two sections in one column, the details of a
//! stored file as label/value rows (its checksum copyable, its modification time with the moment
//! muted beside it) and its tags as chips. Narrower than 880 px, so the sections stack. Copy the
//! checksum or press a chip: the line under the sheet says what was copied.

use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::property_sheet::{Body, PropertySheet, PropertySheetEvent, Row, Section};

fn row(label: &'static str, value: &'static str) -> Row {
    Row {
        label: label.into(),
        value: value.into(),
        ..Row::default()
    }
}

fn sections() -> Vec<Section> {
    vec![
        Section {
            title: "Details".into(),
            count: false,
            body: Body::Rows(vec![
                row("Owner", "Mina Okafor"),
                row("Size", "4.2 MB"),
                Row {
                    secondary: "2026-11-25 16:40".into(),
                    ..row("Modified", "yesterday")
                },
                Row {
                    mono: true,
                    copyable: true,
                    ..row("Checksum", "sha256:7c1e0b9a4f52d3e8")
                },
            ]),
        },
        Section {
            title: "Tags".into(),
            count: true,
            body: Body::Chips(vec![
                "quarterly-report".into(),
                "finance".into(),
                "shared".into(),
            ]),
        },
    ]
}

struct PropertySheetMinimal {
    sheet: Entity<PropertySheet>,
    last: Option<SharedString>,
    _events: Subscription,
}

impl PropertySheetMinimal {
    fn new(cx: &mut Context<Self>) -> Self {
        let sheet = cx.new(|cx| PropertySheet::new(sections(), cx));
        let _events = cx.subscribe(&sheet, |this, _, event: &PropertySheetEvent, cx| {
            if let PropertySheetEvent::Copied { value, .. } = event {
                this.last = Some(format!("Copied {value}").into());
                cx.notify();
            }
        });
        Self {
            sheet,
            last: None,
            _events,
        }
    }
}

impl Render for PropertySheetMinimal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .border_1()
                        .border_color(theme.border)
                        .overflow_hidden()
                        .child(self.sheet.clone()),
                )
                .child(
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
    cx.new(PropertySheetMinimal::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "property-sheet-minimal",
        title: "Property sheet, two sections",
        subject: Subject::Template("property-sheet"),
        size: (640, 460),
        source: include_str!("property_sheet_minimal.rs"),
        build,
    }
}
