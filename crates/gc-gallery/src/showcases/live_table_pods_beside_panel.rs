//! The `live-table` template beside the `detail-panel` block, at the widths a 1,280 px window
//! leaves them next to a navigation column: the table 632 px, its frame included, the panel
//! 380 px. Pods of a cluster in six columns without widths (Name as the primary column,
//! Namespace as a quiet one, Ready, Status, Restarts as a short count with a note and Age), with
//! content hints for all but Age. Every header stays whole, Namespace included; Name gives width
//! back last. Status cells carry a tone: a dot and the word, the text in the body colour except
//! a failing pod's (danger) and a finished one's (muted). Restarts carry theirs without a dot,
//! in the count's colour, and end in a muted note of when the last one was. Select a row: the
//! panel says once what the row says (kind, namespace and age in its header, the status line,
//! then the other cells, the restart count read as the table reads it), with an Open button;
//! Open and a copy button say on the line under the panel what was heard. Close the panel and
//! the selection goes.

use std::collections::HashMap;
use std::rc::Rc;

use gc_showcase::gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div, px,
};
use gc_showcase::{Showcase, Subject};
use gc_templates::detail_panel::{
    self, Body, Detail, DetailAction, DetailPanel, DetailPanelEvent, DetailStatus, Field, Group,
};
use gc_templates::live_table::{
    ColumnKind, ColumnSpec, EmptyState, LiveTable, LiveTableEvent, RowSource, Tone, ToneMark,
    cell_chars,
};

/// Namespace, name, ready containers, status, its tone, restarts (with when the last one was)
/// and age of each pod.
type Pod = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Tone,
    &'static str,
    &'static str,
);

#[rustfmt::skip]
pub(crate) const PODS: [Pod; 14] = [
    ("kube-system", "coredns-5d78c9869d-8xk2p", "1/1", "Running", Tone::Success, "0", "41d"),
    ("kube-system", "coredns-5d78c9869d-q7m4z", "1/1", "Running", Tone::Success, "0", "41d"),
    ("kube-system", "etcd-control-plane-1", "1/1", "Running", Tone::Success, "2 (9d ago)", "41d"),
    ("kube-system", "kube-proxy-6tq9w", "1/1", "Running", Tone::Success, "0", "41d"),
    ("cert-manager", "cert-manager-webhook-7fb48d6c5-zr4lx", "0/1", "Pending", Tone::Warning, "0", "3m"),
    ("cert-manager", "cert-manager-7d9f5c8b6-xk2lp", "1/1", "Running", Tone::Success, "0", "12d"),
    ("ingress-nginx", "ingress-nginx-controller-6f8d9c7b4-k8s2m", "0/1", "CrashLoopBackOff", Tone::Danger, "14 (2m ago)", "6h"),
    ("ingress-nginx", "ingress-nginx-admission-create-x2v9q", "0/1", "Completed", Tone::Muted, "0", "12d"),
    ("monitoring", "prometheus-server-0", "2/2", "Running", Tone::Success, "1 (3d ago)", "12d"),
    ("monitoring", "grafana-6b7f4d8c9-p5n2r", "1/1", "Running", Tone::Success, "0", "12d"),
    ("monitoring", "node-exporter-4hq7t", "1/1", "Running", Tone::Success, "0", "12d"),
    ("default", "web-frontend-7c9d8f6b5-2kx8w", "1/1", "Running", Tone::Success, "0", "2d"),
    ("default", "web-frontend-7c9d8f6b5-9mq4t", "0/1", "ContainerCreating", Tone::Warning, "0", "8s"),
    ("default", "report-generator-28417920-hz6vd", "0/1", "Completed", Tone::Muted, "0", "5h"),
];
pub(crate) const COLUMNS: usize = 6;
const NAME: usize = 0;
const NAMESPACE: usize = 1;
const STATUS: usize = 3;
const RESTARTS: usize = 4;
/// Age gives no content hint, as a client that does not measure ages.
const AGE: usize = 5;
/// Restarts at which a pod's count warns, and at which it needs a person.
const RESTARTS_WARN: u32 = 1;
const RESTARTS_FAIL: u32 = 10;
/// The widths a 1,280 px window leaves the table (its frame included) and the panel.
const TABLE_WIDTH: f32 = 632.;
const PANEL_WIDTH: f32 = 380.;

/// A cell's whole text: restarts with their note.
fn text(pod: &Pod, column: usize) -> &'static str {
    match column {
        NAME => pod.1,
        NAMESPACE => pod.0,
        2 => pod.2,
        STATUS => pod.3,
        RESTARTS => pod.5,
        _ => pod.6,
    }
}

/// A cell's text and its note: `14 (2m ago)` is the count `14` and the note `(2m ago)`.
fn split(text: &'static str) -> (&'static str, &'static str) {
    text.split_once(' ').unwrap_or((text, ""))
}

/// A pod's restart count as a tone: none plain, a few warning, many danger.
fn restarts_tone(pod: &Pod) -> Tone {
    match split(pod.5).0.parse::<u32>().unwrap_or(0) {
        count if count >= RESTARTS_FAIL => Tone::Danger,
        count if count >= RESTARTS_WARN => Tone::Warning,
        _ => Tone::Plain,
    }
}

pub(crate) fn id(pod: usize) -> SharedString {
    format!("pod-{pod}").into()
}

/// The pods in their own order, with an index from id to position and each column's longest
/// text, measured once.
pub(crate) struct Pods {
    index: HashMap<SharedString, usize>,
    chars: [usize; COLUMNS],
}

impl Pods {
    pub(crate) fn new() -> Self {
        let mut chars = [0; COLUMNS];
        for (column, chars) in chars.iter_mut().enumerate() {
            *chars = PODS
                .iter()
                .map(|pod| {
                    let (text, note) = split(text(pod, column));
                    cell_chars(text, note)
                })
                .max()
                .unwrap_or(0);
        }
        Self {
            index: (0..PODS.len()).map(|pod| (id(pod), pod)).collect(),
            chars,
        }
    }
}

impl RowSource for Pods {
    fn len(&self) -> usize {
        PODS.len()
    }

    fn row_id(&self, row: usize) -> SharedString {
        id(row)
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.index.get(id).copied()
    }

    fn cell(&self, row: usize, column: usize) -> SharedString {
        PODS.get(row)
            .map(|pod| split(text(pod, column)).0.into())
            .unwrap_or_default()
    }

    fn note(&self, row: usize, column: usize) -> SharedString {
        PODS.get(row)
            .map(|pod| split(text(pod, column)).1.into())
            .unwrap_or_default()
    }

    fn tone(&self, row: usize, column: usize) -> Tone {
        match PODS.get(row) {
            Some(pod) if column == STATUS => pod.4,
            Some(pod) if column == RESTARTS => restarts_tone(pod),
            _ => Tone::Plain,
        }
    }

    fn column_chars(&self, column: usize) -> Option<usize> {
        (column != AGE).then(|| self.chars[column])
    }
}

pub(crate) fn columns() -> Vec<ColumnSpec> {
    let column = |title: &'static str, kind| ColumnSpec {
        title: title.into(),
        kind,
        sort: None,
        width: None,
        primary: title == "Name",
        quiet: title == "Namespace",
        mark: if title == "Restarts" {
            ToneMark::Text
        } else {
            ToneMark::Dot
        },
    };
    vec![
        column("Name", ColumnKind::Text),
        column("Namespace", ColumnKind::Text),
        column("Ready", ColumnKind::Short),
        column("Status", ColumnKind::Short),
        column("Restarts", ColumnKind::Short),
        column("Age", ColumnKind::Age),
    ]
}

/// The panel's tone for the table's.
fn panel_tone(tone: Tone) -> detail_panel::Tone {
    match tone {
        Tone::Plain => detail_panel::Tone::Neutral,
        Tone::Muted => detail_panel::Tone::Muted,
        Tone::Success => detail_panel::Tone::Positive,
        Tone::Warning => detail_panel::Tone::Warning,
        Tone::Danger => detail_panel::Tone::Critical,
    }
}

fn detail(pod: &Pod) -> Detail {
    let (restarts, note) = split(pod.5);
    Detail {
        title: pod.1.into(),
        subtitle: format!("Pod · {} · {}", pod.0, pod.6).into(),
        status: Some(DetailStatus {
            text: pod.3.into(),
            tone: panel_tone(pod.4),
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
                Field {
                    label: "Ready".into(),
                    value: pod.2.into(),
                    ..Field::default()
                },
                Field {
                    label: "Restarts".into(),
                    value: restarts.into(),
                    note: note.into(),
                    tone: panel_tone(restarts_tone(pod)),
                    mark: detail_panel::ToneMark::Text,
                    ..Field::default()
                },
            ]),
            ..Group::default()
        }],
        ..Detail::default()
    }
}

struct PodsBesidePanel {
    table: Entity<LiveTable>,
    pods: Rc<Pods>,
    panel: Entity<DetailPanel>,
    open: bool,
    /// What the panel last reported, on the line under it.
    last: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

impl Render for PodsBesidePanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                div()
                    .w(px(TABLE_WIDTH))
                    .h_full()
                    .flex_shrink_0()
                    .child(self.table.clone()),
            )
            .child(
                v_flex()
                    .w(px(PANEL_WIDTH))
                    .h_full()
                    .flex_shrink_0()
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .children(self.open.then(|| self.panel.clone())),
                    )
                    .child(
                        div()
                            .flex_none()
                            .h_6()
                            .px_4()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .truncate()
                            .children(self.last.clone()),
                    ),
            )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let pods = Rc::new(Pods::new());
        let table = cx.new(|cx| {
            LiveTable::new(
                "Pods",
                columns(),
                pods.clone(),
                EmptyState::Arriving,
                window,
                cx,
            )
        });
        // The failing ingress controller is selected, as after a click.
        table.update(cx, |table, cx| table.select(Some(id(6)), cx));
        let panel = cx.new(|cx| DetailPanel::new(detail(&PODS[6]), cx));
        let subscriptions = vec![
            cx.subscribe(
                &table,
                |this: &mut PodsBesidePanel, _, event: &LiveTableEvent, cx| {
                    match event {
                        LiveTableEvent::RowSelected { id } => {
                            let pod = this.pods.index_of(id).and_then(|row| PODS.get(row));
                            if let Some(pod) = pod {
                                this.panel
                                    .update(cx, |panel, cx| panel.set_detail(detail(pod), cx));
                                this.open = true;
                                this.last = None;
                            }
                        }
                        LiveTableEvent::SelectionCleared => {
                            this.open = false;
                            this.last = None;
                        }
                        LiveTableEvent::SortRequested { .. }
                        | LiveTableEvent::RowActivated { .. }
                        | LiveTableEvent::LinkActivated { .. } => {}
                    }
                    cx.notify();
                },
            ),
            cx.subscribe(
                &panel,
                |this: &mut PodsBesidePanel, _, event: &DetailPanelEvent, cx| {
                    this.last = match event {
                        DetailPanelEvent::CloseRequested => {
                            this.open = false;
                            this.table.update(cx, |table, cx| table.select(None, cx));
                            None
                        }
                        DetailPanelEvent::Action(id) => Some(format!("Action {id}").into()),
                        DetailPanelEvent::Copied { label, value } => {
                            Some(format!("Copied {label}: {value}").into())
                        }
                        DetailPanelEvent::LinkActivated { group, field } => {
                            Some(format!("Link {group}.{field}").into())
                        }
                        DetailPanelEvent::MoreActivated { group } => {
                            Some(format!("More {group}").into())
                        }
                    };
                    cx.notify();
                },
            ),
        ];
        PodsBesidePanel {
            table,
            pods,
            panel,
            open: true,
            last: None,
            _subscriptions: subscriptions,
        }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "live-table-pods-beside-panel",
        title: "Live table, pods beside a detail panel",
        subject: Subject::Template("live-table"),
        size: (1012, 640),
        source: include_str!("live_table_pods_beside_panel.rs"),
        build,
    }
}
