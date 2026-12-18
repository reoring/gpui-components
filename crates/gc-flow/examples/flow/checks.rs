//! Advisory checks always use the full document, independently of the debugger and camera.

use std::{
    collections::{HashMap, hash_map::Entry},
    ops::Range,
    sync::Arc,
};

use super::{
    Example,
    catalog::{self, DraftValue, Operation},
    jobs::{Failure, Job, evaluate},
};
use gc_flow::{
    Endpoint, Flow, Node, NodeId, NodeShape, PluginValue, Revision, Role as PortRole, WorkflowIssue,
};
use gpui_kit::component::{
    ActiveTheme as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::{prelude::*, *};

#[derive(Default)]
pub(super) struct Checks {
    pub(super) open: bool,
    base: Option<(Revision, u64)>,
    issues: Vec<WorkflowIssue>,
    structural: usize,
    label: SharedString,
}

impl Checks {
    fn refresh<N>(
        &mut self,
        flow: &Flow<N, ()>,
        draft_revision: u64,
        branch: &str,
        read: impl Fn(&N) -> Option<DraftValue>,
    ) {
        let base = (flow.revision(), draft_revision);
        if self.base == Some(base) {
            return;
        }
        if self.base.is_some_and(|(revision, _)| revision == base.0) {
            self.issues.truncate(self.structural);
        } else {
            self.issues = flow.workflow_issues();
            self.structural = self.issues.len();
        }
        check_values(flow, branch, read, &mut self.issues);
        self.label = match self.issues.len() {
            0 => "Checks · OK".into(),
            1 => "Checks · 1 issue".into(),
            count => format!("Checks · {count} issues").into(),
        };
        self.base = Some(base);
    }
}

fn operation<N>(node: &Node<N>) -> Option<Operation> {
    match node.shape {
        NodeShape::Group => None,
        NodeShape::Reroute => Some(Operation::Relay),
        NodeShape::Card => catalog::spec(&node.kind).map(|spec| spec.operation),
    }
}

fn check_values<N>(
    flow: &Flow<N, ()>,
    branch: &str,
    read: impl Fn(&N) -> Option<DraftValue>,
    issues: &mut Vec<WorkflowIssue>,
) {
    let mut outputs: HashMap<NodeId, Option<(PluginValue, u32)>> = HashMap::new();
    let mut path = Vec::new();
    let mut context = None;
    for mut node in flow.nodes() {
        let Some(mut op @ (Operation::Branch | Operation::Plugin(_))) = operation(node) else {
            continue;
        };
        // Walk only dependencies of checkable cards. Mark before descending so a
        // cycle stops here; unresolved values and failures also stay unknown.
        while let Entry::Vacant(slot) = outputs.entry(node.id) {
            slot.insert(None);
            match op {
                Operation::Signal | Operation::Meter | Operation::Log => break,
                Operation::Branch | Operation::Number | Operation::Text => {
                    path.push((node, op, None));
                    break;
                }
                Operation::Plugin(_) | Operation::Relay | Operation::Length => {
                    let Some(edge) = flow.incoming_single(Endpoint {
                        node: node.id,
                        role: PortRole::Target,
                        key: 0,
                    }) else {
                        break;
                    };
                    let source = edge.connection.source;
                    path.push((node, op, Some(source)));
                    node = flow.node(source.node).expect("validated wire");
                    let Some(next) = operation(node) else { break };
                    op = next;
                }
            }
        }
        // Reuse just the pure evaluator, never the run scheduler or workers. A
        // skipped port or failed transform stops this path without blaming its tail.
        for (node, operation, source) in path.drain(..).rev() {
            let input = if let Some(source) = source {
                let Some((value, key)) = outputs.get(&source.node).and_then(Option::as_ref) else {
                    break;
                };
                if *key != source.key {
                    break;
                }
                Some(value.clone())
            } else {
                None
            };
            let result = evaluate(Job {
                operation,
                draft: read(&node.data),
                input,
                branch: Arc::clone(context.get_or_insert_with(|| Arc::new(branch.to_owned()))),
                signalled: false,
            });
            match result {
                Ok(output) => {
                    outputs.insert(node.id, Some(output));
                }
                Err(Failure::Permanent(message)) => {
                    issues.push(WorkflowIssue {
                        node: node.id,
                        port: None,
                        message: message.into(),
                    });
                    break;
                }
                Err(Failure::Transient(_)) => break,
            }
        }
    }
}

impl Example {
    pub(super) fn refresh_checks(&mut self, cx: &App) {
        self.checks
            .refresh(&self.flow, self.draft_revision, &self.branch, |data| {
                data.as_ref().map(|draft| draft.save(cx))
            });
    }

    pub(super) fn checks_button(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("workflow-checks")
            .small()
            .label(self.checks.label.clone())
            .selected(self.checks.open)
            .tooltip(if self.checks.open {
                "Return to the run log"
            } else {
                "Show automatic checks for the whole flow"
            })
            .on_click(cx.listener(|host, _: &ClickEvent, _, cx| {
                host.checks.open = !host.checks.open;
                cx.notify();
            }))
            .into_any_element()
    }

    pub(super) fn checks_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let count = self.checks.issues.len();
        let base = (self.flow.revision(), self.draft_revision);
        let body = if count == 0 {
            div()
                .text_color(cx.theme().success)
                .child("No issues found.")
                .into_any_element()
        } else {
            uniform_list(
                "workflow-issues",
                count,
                cx.processor(move |host, range: Range<usize>, _, cx| {
                    if base != (host.flow.revision(), host.draft_revision) {
                        return Vec::new();
                    }
                    range.map(|i| host.issue_row(i, cx)).collect()
                }),
            )
            .size_full()
            .into_any_element()
        };
        v_flex()
            .id("checks-panel")
            .aria_label("Workflow checks")
            .w_full()
            .flex_1()
            .min_h_0()
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .text_xs()
            .line_height(px(18.))
            .p_3()
            .gap_2()
            .overflow_hidden()
            .child(
                h_flex()
                    .flex_shrink_0()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Workflow checks"),
                    )
                    .child(
                        Button::new("checks-return")
                            .ghost()
                            .xsmall()
                            .label("Run log")
                            .on_click(cx.listener(|host, _: &ClickEvent, _, cx| {
                                host.checks.open = false;
                                cx.notify();
                            })),
                    ),
            )
            .child(div().flex_1().min_h_0().overflow_hidden().child(body))
            .into_any_element()
    }

    fn issue_row(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let issue = &self.checks.issues[index];
        let id = issue.node;
        let base = (self.flow.revision(), self.draft_revision);
        let node = self.flow.node(id).expect("current workflow issue");
        let title = format!("{} #{}", node.kind, id.0);
        let detail = match issue.port {
            Some(key) => {
                let input = Endpoint {
                    node: id,
                    role: PortRole::Target,
                    key,
                };
                let socket = self.flow.handle(input).expect("checked input").socket;
                format!("{} · {}", issue.message, catalog::type_name(socket))
            }
            None => issue.message.clone(),
        };
        let label = SharedString::from(format!("Reveal {title} · {detail}"));
        let hover = cx.theme().list_hover;
        v_flex()
            .id(("workflow-issue", index))
            .role(Role::Button)
            .aria_label(label.clone())
            .w_full()
            .h(px(50.))
            .justify_center()
            .px_1()
            .rounded_md()
            .cursor_pointer()
            .hover(move |row| row.bg(hover))
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child("Reveal"),
                    ),
            )
            .child(div().truncate().text_color(cx.theme().danger).child(detail))
            .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
            .on_click(cx.listener(move |host, _: &ClickEvent, window, cx| {
                if host.checks.open && base == (host.flow.revision(), host.draft_revision) {
                    host.reveal(id, window, cx);
                    cx.notify();
                }
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::Checks;
    use crate::catalog::{self, DraftValue, Operation};
    use crate::plugins;
    use gc_flow::{
        Connection, Edge, EdgeId, Edit, EditRequest, Endpoint, Flow, History, Node, NodeId,
        NodeShape, Role, Vec2,
    };

    fn card(id: u64, kind: &str) -> Node<Option<DraftValue>> {
        let spec = catalog::spec(kind).unwrap();
        let data = match spec.operation {
            Operation::Branch => Some(DraftValue::Text("true".into())),
            Operation::Plugin(kind) => {
                let (plugin, _) = plugins::registry().get(kind).unwrap();
                Some(DraftValue::Plugin {
                    plugin: kind.into(),
                    version: plugin.version,
                    config: (plugin.defaults)(),
                })
            }
            _ => None,
        };
        Node {
            id: NodeId(id),
            shape: NodeShape::Card,
            collapsed: false,
            kind: kind.to_owned(),
            parent: None,
            position: Vec2::ZERO,
            size: spec.size,
            min_size: spec.min,
            handles: spec.ports.to_vec(),
            data,
        }
    }

    fn wire(from: u64, key: u32, to: u64) -> Edge<()> {
        Edge {
            id: EdgeId(to),
            connection: Connection {
                source: Endpoint {
                    node: NodeId(from),
                    role: Role::Source,
                    key,
                },
                target: Endpoint {
                    node: NodeId(to),
                    role: Role::Target,
                    key: 0,
                },
            },
            data: (),
        }
    }

    fn findings(checks: &Checks) -> Vec<(u64, Option<u32>)> {
        checks.issues.iter().map(|i| (i.node.0, i.port)).collect()
    }

    #[test]
    fn checks_follow_only_known_values_and_report_the_first_failure() {
        // Downstream first: evaluating every preview independently would walk
        // the same chain for each transform and repeat failures on its tail.
        let nodes = vec![
            card(6, "Parse"),
            card(5, "Format"),
            card(4, "Scale"),
            card(3, "Parse"),
            card(7, "Parse"),
            card(8, "Signal"),
            card(9, "Parse"),
            card(1, "Branch"),
        ];
        let edges = vec![
            wire(1, 0, 3),
            wire(3, 0, 4),
            wire(4, 0, 5),
            wire(5, 0, 6),
            wire(1, 1, 7),
            wire(8, 0, 9),
        ];
        let mut flow = Flow::try_new(nodes, edges).unwrap();
        let relay = flow
            .plan_reroute(EdgeId(3), Vec2::ZERO, NodeId(2), None, EdgeId(2), ())
            .unwrap();
        History::new(0).change(&mut flow, relay).unwrap();

        let mut checks = Checks::default();
        checks.refresh(&flow, 0, "not a number", Clone::clone);
        assert_eq!(findings(&checks), [(3, None)]);
        checks.refresh(&flow, 1, "1e308", Clone::clone);
        assert_eq!(findings(&checks), [(4, None)]);
        checks.refresh(&flow, 2, " 0 ", Clone::clone);
        assert!(checks.issues.is_empty());
    }

    #[test]
    fn draft_fixes_disconnects_and_undo_replace_stale_findings() {
        let nodes = vec![card(1, "Branch"), card(2, "Parse"), card(3, "Scale")];
        let mut flow = Flow::try_new(nodes, vec![wire(1, 0, 2), wire(2, 0, 3)]).unwrap();
        let mut checks = Checks::default();
        checks.refresh(&flow, 0, "0", |data| match data {
            Some(DraftValue::Text(_)) => Some(DraftValue::Text("branch = main".into())),
            _ => data.clone(),
        });
        assert_eq!(findings(&checks), [(1, None)]);
        assert_eq!(checks.issues[0].message, "Invalid condition");
        checks.refresh(&flow, 1, "0", Clone::clone);
        assert!(checks.issues.is_empty());

        let mut history = History::new(1);
        let disconnect = EditRequest {
            base: flow.revision(),
            edit: Edit::Disconnect(EdgeId(2)),
        };
        history.apply(&mut flow, disconnect, None).unwrap();
        checks.refresh(&flow, 1, "0", Clone::clone);
        assert_eq!(findings(&checks), [(2, Some(0))]);
        checks.refresh(&flow, 2, "NaN", Clone::clone);
        assert_eq!(findings(&checks), [(2, Some(0))]);
        assert!(history.undo(&mut flow));
        checks.refresh(&flow, 2, "NaN", Clone::clone);
        assert_eq!(findings(&checks), [(2, None)]);
    }

    #[test]
    fn a_converter_cycle_has_no_known_input_for_its_consumer() {
        let nodes = vec![card(3, "Scale"), card(1, "Parse"), card(2, "Format")];
        let edges = vec![wire(1, 0, 3), wire(1, 0, 2), wire(2, 0, 1)];
        let flow = Flow::try_new(nodes, edges).unwrap();
        let mut checks = Checks::default();
        checks.refresh(&flow, 0, "main", Clone::clone);
        assert_eq!(findings(&checks), [(1, None), (2, None)]);
    }
}
