//! The `property-sheet` block with rows that read as more than text: an object's details where a
//! state is a dot and its word (`Running` in the success colour's dot, a restart count in the
//! warning's), a value that names another object or an address is a link (the node, the service
//! account, a dashboard), and a container's further values are a quiet line under its image
//! (`Ports 8080, 9090`). Narrower than 880 px, so the sections stack. Open a link: the line under
//! the sheet says which.

use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::property_sheet::{Body, PropertySheet, PropertySheetEvent, Row, Section, Tone};

fn row(label: &'static str, value: &'static str) -> Row {
    Row {
        label: label.into(),
        value: value.into(),
        ..Row::default()
    }
}

fn toned(label: &'static str, value: &'static str, tone: Tone) -> Row {
    Row {
        tone: Some(tone),
        ..row(label, value)
    }
}

fn link(label: &'static str, value: &'static str) -> Row {
    Row {
        link: true,
        ..row(label, value)
    }
}

fn container(name: &'static str, image: &'static str, below: &'static str) -> Row {
    Row {
        mono: true,
        below: below.into(),
        ..row(name, image)
    }
}

fn sections() -> Vec<Section> {
    vec![
        Section {
            title: "Details".into(),
            count: false,
            body: Body::Rows(vec![
                toned("Status", "Running", Tone::Positive),
                toned("Restarts", "4", Tone::Warning),
                link("Node", "worker-7f2kq"),
                link("Service account", "api-gateway"),
                row("Priority class", "standard"),
                link("Dashboard", "https://grafana.example.com/d/api-gateway"),
            ]),
        },
        Section {
            title: "Containers".into(),
            count: true,
            body: Body::Rows(vec![
                container(
                    "gateway",
                    "registry.example.com/storefront/api-gateway:2.14.1",
                    "Ports 8080, 9090",
                ),
                container(
                    "proxy",
                    "registry.example.com/platform/envoy-sidecar:1.31.2",
                    "",
                ),
            ]),
        },
    ]
}

/// What the line under the sheet says after `event`: for a link, the row as the application
/// would look it up in what it gave the sheet, to open it.
fn say(sections: &[Section], event: &PropertySheetEvent) -> SharedString {
    match event {
        PropertySheetEvent::LinkActivated { section, index } => {
            let row = match sections.get(*section).map(|section| &section.body) {
                Some(Body::Rows(rows)) => rows.get(*index),
                _ => None,
            };
            row.map(|row| format!("Opened {} {}", row.label, row.value).into())
                .unwrap_or_default()
        }
        PropertySheetEvent::Copied { label, .. } => format!("Copied {label}").into(),
    }
}

struct PropertySheetValuesDemo {
    sheet: Entity<PropertySheet>,
    last: Option<SharedString>,
    _events: Subscription,
}

impl PropertySheetValuesDemo {
    fn new(cx: &mut Context<Self>) -> Self {
        let given = sections();
        let sheet = cx.new(|cx| PropertySheet::new(given.clone(), cx));
        let _events = cx.subscribe(&sheet, move |this, _, event: &PropertySheetEvent, cx| {
            this.last = Some(say(&given, event));
            cx.notify();
        });
        Self {
            sheet,
            last: None,
            _events,
        }
    }
}

impl Render for PropertySheetValuesDemo {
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
    cx.new(PropertySheetValuesDemo::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "property-sheet-values",
        title: "Property sheet: toned, linked and annotated values",
        subject: Subject::Template("property-sheet"),
        size: (720, 480),
        source: include_str!("property_sheet_values.rs"),
        build,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_names_the_row_it_was_pressed_on() {
        let given = sections();
        let event = PropertySheetEvent::LinkActivated {
            section: 0,
            index: 2,
        };
        assert_eq!(say(&given, &event).as_ref(), "Opened Node worker-7f2kq");
        let nothing = PropertySheetEvent::LinkActivated {
            section: 1,
            index: 9,
        };
        assert_eq!(say(&given, &nothing).as_ref(), "");
    }
}
