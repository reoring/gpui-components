//! The `live-table` template with link cells: the pods of `live-table-pods-beside-panel` with a
//! Node column, each pod's node a link, and the quiet Namespace column a link too (muted, still
//! underlined). Click a node or a namespace: the line under the table says which link was
//! activated, where an application would open the node or the namespace; the row is not
//! selected by it. A click beside the link's text selects the row as before. With a row selected,
//! Right walks its links (a focus ring on the link walked to), Left walks back and from the first
//! link returns to the row, and Enter activates the link walked to, or the row when there is none.

use std::rc::Rc;

use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::live_table::{
    ColumnKind, ColumnSpec, EmptyState, LiveTable, LiveTableEvent, RowSource, Tone, ToneMark,
};

use super::live_table_pods_beside_panel::{PODS, Pods, columns, id};

/// The nodes the pods run on: the control plane's pods on the first.
const NODES: [&str; 3] = ["control-plane-1", "worker-7f2kq", "worker-9m4tx"];
/// The column the Node column is inserted at, before Age; the pods' own columns after it move
/// one to the right.
const NODE: usize = 5;
const NAMESPACE: usize = 1;
/// The failing ingress controller, selected as after a click.
const SELECTED: usize = 6;

/// The node pod `pod` runs on.
fn node(pod: usize) -> &'static str {
    match PODS.get(pod) {
        Some(pod) if pod.0 == "kube-system" => NODES[0],
        _ => NODES[1 + pod % 2],
    }
}

/// The pods, with a Node column before Age; Namespace and Node are links.
struct LinkedPods {
    pods: Pods,
}

impl LinkedPods {
    /// The pods' own column shown at `column`.
    fn own(column: usize) -> usize {
        if column > NODE { column - 1 } else { column }
    }
}

impl RowSource for LinkedPods {
    fn len(&self) -> usize {
        self.pods.len()
    }

    fn row_id(&self, row: usize) -> SharedString {
        self.pods.row_id(row)
    }

    fn index_of(&self, id: &str) -> Option<usize> {
        self.pods.index_of(id)
    }

    fn cell(&self, row: usize, column: usize) -> SharedString {
        match column {
            NODE => node(row).into(),
            _ => self.pods.cell(row, Self::own(column)),
        }
    }

    fn note(&self, row: usize, column: usize) -> SharedString {
        match column {
            NODE => SharedString::default(),
            _ => self.pods.note(row, Self::own(column)),
        }
    }

    fn tone(&self, row: usize, column: usize) -> Tone {
        match column {
            NODE => Tone::Plain,
            _ => self.pods.tone(row, Self::own(column)),
        }
    }

    fn column_chars(&self, column: usize) -> Option<usize> {
        match column {
            NODE => NODES.iter().map(|node| node.chars().count()).max(),
            _ => self.pods.column_chars(Self::own(column)),
        }
    }

    fn link(&self, _row: usize, column: usize) -> bool {
        column == NAMESPACE || column == NODE
    }
}

fn linked_columns() -> Vec<ColumnSpec> {
    let mut columns = columns();
    let node = ColumnSpec {
        title: "Node".into(),
        kind: ColumnKind::Text,
        sort: None,
        width: None,
        primary: false,
        quiet: false,
        mark: ToneMark::Dot,
    };
    columns.insert(NODE, node);
    columns
}

struct LinksDemo {
    table: Entity<LiveTable>,
    selected: Option<SharedString>,
    /// The link last activated: its column's title and its text, and the pod's name.
    followed: Option<(SharedString, SharedString, SharedString)>,
    _events: Subscription,
}

impl LinksDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let source = Rc::new(LinkedPods { pods: Pods::new() });
        let rows = source.clone();
        let table = cx.new(|cx| {
            let mut table = LiveTable::new(
                "Pods",
                linked_columns(),
                rows,
                EmptyState::Arriving,
                window,
                cx,
            );
            table.select(Some(id(SELECTED)), cx);
            table
        });
        let _events = cx.subscribe(&table, move |this, _, event: &LiveTableEvent, cx| {
            match event {
                LiveTableEvent::RowSelected { id } => this.selected = Some(id.clone()),
                LiveTableEvent::SelectionCleared => this.selected = None,
                LiveTableEvent::LinkActivated { id, column } => {
                    this.followed = source.index_of(id).map(|row| {
                        let title = linked_columns()
                            .get(*column)
                            .map(|spec| spec.title.clone())
                            .unwrap_or_default();
                        (title, source.cell(row, *column), source.cell(row, 0))
                    });
                }
                LiveTableEvent::SortRequested { .. } | LiveTableEvent::RowActivated { .. } => {}
            }
            cx.notify();
        });
        Self {
            table,
            selected: Some(id(SELECTED)),
            followed: None,
            _events,
        }
    }
}

impl Render for LinksDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pod = |id: &SharedString| {
            id.strip_prefix("pod-")
                .and_then(|ix| ix.parse::<usize>().ok())
                .and_then(|ix| PODS.get(ix))
                .map_or("", |pod| pod.1)
        };
        let selected = match &self.selected {
            Some(id) => format!("Selected: {}", pod(id)),
            None => "No pod selected".to_owned(),
        };
        let followed = match &self.followed {
            Some((column, text, of)) => format!("Opened link: {column} {text} (of {of})"),
            None => {
                "No link opened: click a namespace or a node, or press Right, then Enter".to_owned()
            }
        };
        let caption = SharedString::from(format!("{selected} · {followed}"));
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_2()
                .child(div().flex_1().min_h_0().child(self.table.clone()))
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(caption),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| LinksDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "live-table-links",
        title: "Live table, link cells",
        subject: Subject::Template("live-table"),
        size: (1240, 600),
        source: include_str!("live_table_links.rs"),
        build,
    }
}
