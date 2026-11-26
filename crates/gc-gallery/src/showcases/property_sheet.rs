//! The `property-sheet` block for a whole object, as an application fills it from the object's
//! summary: Metadata rows (the identifiers in the mono font and copyable, the creation time with
//! its moment muted beside it), Labels as chips with a long one cut short, Annotations with a
//! long JSON value clamped, Owners as links (one that cannot be opened is plain text) with a
//! `controller` mark, Finalizers, and a Conditions table with a tone per status and a message
//! under one row. Wider than 880 px, so the sections stand in two columns. Copy a value or press
//! a chip, open an owner, or press Show more: the line under the sheet says what happened.

use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::property_sheet::{
    Body, Cell, Entry, LinkItem, PropertySheet, PropertySheetEvent, Row, Section, Table, TableRow,
    Tone,
};

const LAST_APPLIED: &str = r#"{"apiVersion":"v1","kind":"Pod","metadata":{"annotations":{"prometheus.io/port":"9090","prometheus.io/scrape":"true"},"labels":{"app.kubernetes.io/name":"api-gateway","app.kubernetes.io/part-of":"storefront","tier":"edge"},"name":"api-gateway-5f7c9b8d6-hk2lp","namespace":"default"},"spec":{"containers":[{"args":["--config=/etc/gateway/gateway.yaml","--log-level=info"],"image":"registry.example.com/storefront/api-gateway:2.14.1","name":"gateway","ports":[{"containerPort":8080,"name":"http"},{"containerPort":9090,"name":"metrics"}],"resources":{"limits":{"cpu":"1","memory":"512Mi"},"requests":{"cpu":"250m","memory":"256Mi"}}},{"image":"registry.example.com/platform/envoy-sidecar:1.31.2","name":"proxy"}],"serviceAccountName":"api-gateway"}}"#;

fn row(label: &'static str, value: &'static str, mono: bool) -> Row {
    Row {
        label: label.into(),
        value: value.into(),
        mono,
        copyable: mono,
        ..Row::default()
    }
}

fn entry(key: &'static str, value: &'static str, mono: bool) -> Entry {
    Entry {
        key: key.into(),
        value: value.into(),
        mono,
        copyable: true,
    }
}

fn condition(
    kind: &'static str,
    status: &'static str,
    tone: Tone,
    reason: &'static str,
    age: &'static str,
) -> TableRow {
    let plain = |text: &'static str| Cell {
        text: text.into(),
        tone: None,
    };
    TableRow {
        cells: vec![
            plain(kind),
            Cell {
                text: status.into(),
                tone: Some(tone),
            },
            plain(reason),
            plain(age),
        ],
        message: SharedString::default(),
    }
}

fn metadata() -> Section {
    Section {
        title: "Metadata".into(),
        count: false,
        body: Body::Rows(vec![
            row("Namespace", "default", false),
            row("UID", "9f3b2c1e-7a44-4b0e-9d1a-5c2f8e6d3b71", true),
            Row {
                secondary: "2026-11-24 09:12:44 UTC".into(),
                ..row("Created", "2d4h ago", false)
            },
            row("Resource version", "4817263", true),
        ]),
    }
}

fn labels() -> Section {
    Section {
        title: "Labels".into(),
        count: true,
        body: Body::Chips(vec![
            "app.kubernetes.io/name=api-gateway".into(),
            "app.kubernetes.io/part-of=storefront".into(),
            "kustomize.toolkit.fluxcd.io/name=storefront-platform-gateway-overlays-production-eu-west-1"
                .into(),
            "pod-template-hash=5f7c9b8d6".into(),
            "tier=edge".into(),
        ]),
    }
}

fn annotations() -> Section {
    Section {
        title: "Annotations".into(),
        count: true,
        body: Body::Entries(vec![
            entry(
                "kubectl.kubernetes.io/last-applied-configuration",
                LAST_APPLIED,
                true,
            ),
            entry(
                "kubectl.kubernetes.io/restartedAt",
                "2026-11-24T09:12:30Z",
                true,
            ),
            entry("prometheus.io/port", "9090", true),
            entry("prometheus.io/scrape", "true", true),
        ]),
    }
}

fn owners() -> Section {
    Section {
        title: "Owners".into(),
        count: true,
        body: Body::Links(vec![
            LinkItem {
                label: "ReplicaSet".into(),
                text: "api-gateway-5f7c9b8d6".into(),
                mark: Some("controller".into()),
                openable: true,
            },
            LinkItem {
                label: "Rollout".into(),
                text: "api-gateway".into(),
                mark: None,
                openable: false,
            },
        ]),
    }
}

fn finalizers() -> Section {
    Section {
        title: "Finalizers".into(),
        count: true,
        body: Body::Lines {
            lines: vec!["storefront.example.com/drain-connections".into()],
            mono: true,
            copyable: true,
        },
    }
}

fn conditions() -> Section {
    let ready = TableRow {
        message: "containers with unready status: [proxy] were ready again after 3 failed \
                  readiness probes"
            .into(),
        ..condition(
            "ContainersReady",
            "True",
            Tone::Positive,
            "ContainersReady",
            "41m",
        )
    };
    let rows = vec![
        condition("PodScheduled", "True", Tone::Positive, "", "2d4h"),
        condition("Initialized", "True", Tone::Positive, "", "2d4h"),
        ready,
        condition("Ready", "True", Tone::Positive, "", "41m"),
        condition("DisruptionTarget", "False", Tone::Muted, "", "2d4h"),
    ];
    Section {
        title: "Conditions".into(),
        count: true,
        body: Body::Table(Table {
            headers: vec![
                "Type".into(),
                "Status".into(),
                "Reason".into(),
                "Changed".into(),
            ],
            rows,
        }),
    }
}

fn sections() -> Vec<Section> {
    vec![
        metadata(),
        labels(),
        annotations(),
        owners(),
        finalizers(),
        conditions(),
    ]
}

/// What the line under the sheet says after `event`: for a link, the link as the application
/// would look it up in what it gave the sheet, to open it.
fn say(sections: &[Section], event: &PropertySheetEvent) -> SharedString {
    match event {
        PropertySheetEvent::LinkActivated { section, index } => {
            let link = match sections.get(*section).map(|section| &section.body) {
                Some(Body::Links(links)) => links.get(*index),
                _ => None,
            };
            link.map(|link| format!("Opened {} {}", link.label, link.text).into())
                .unwrap_or_default()
        }
        PropertySheetEvent::Copied { label, .. } => format!("Copied {label}").into(),
    }
}

struct PropertySheetDemo {
    sheet: Entity<PropertySheet>,
    last: Option<SharedString>,
    _events: Subscription,
}

impl PropertySheetDemo {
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

impl Render for PropertySheetDemo {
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
    cx.new(PropertySheetDemo::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "property-sheet",
        title: "Property sheet",
        subject: Subject::Template("property-sheet"),
        size: (1200, 860),
        source: include_str!("property_sheet.rs"),
        build,
    }
}
