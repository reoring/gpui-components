//! One local run. The host owns time; only `advance` crosses a frontier.

use super::Document;
use super::catalog::{CATALOG, DraftValue, Operation};
use gc_flow::{EdgeId, Endpoint, Flow, NodeId, NodeShape, NodeStatus, Role};
use gpui_kit::App;
use smallvec::SmallVec;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::Write;
use std::rc::Rc;

#[derive(Clone)]
enum Value {
    // Share the saved string across both Branch outputs, fan-out and relays.
    Text(Rc<String>),
    Number(f64),
}

fn evaluate(
    operation: Operation,
    draft: Option<DraftValue>,
    input: Option<&Value>,
) -> Result<Value, &'static str> {
    match (operation, draft, input) {
        (
            Operation::Text,
            Some(DraftValue::Text(text) | DraftValue::Choice { choice: text }),
            _,
        ) => Ok(Value::Text(Rc::new(text))),
        (Operation::Number, Some(DraftValue::Number { number, enabled }), _) => {
            Ok(Value::Number(if enabled { number.into() } else { 0. }))
        }
        (Operation::Text | Operation::Number, _, _) => Err("missing value"),
        (_, _, None) => Err("missing input"),
        (Operation::Length, _, Some(Value::Text(text))) => {
            Ok(Value::Number(text.chars().count() as f64))
        }
        (Operation::Log, _, Some(value @ Value::Text(_)))
        | (Operation::Meter, _, Some(value @ Value::Number(_)))
        | (Operation::Relay, _, Some(value)) => Ok(value.clone()),
        _ => Err("wrong input type"),
    }
}

struct Step {
    operation: Operation,
    status: NodeStatus,
    outgoing: SmallVec<[(EdgeId, NodeId); 1]>,
}

#[derive(Default)]
pub(super) struct Execution {
    steps: HashMap<NodeId, Step>,
    frontier: VecDeque<(NodeId, Value)>,
    transfers: HashSet<EdgeId>,
    succeeded: usize,
    failed: usize,
    failure: Option<&'static str>,
    last_sink: Option<Value>,
    summary: String,
}

impl Execution {
    pub(super) fn start(flow: &Document, cx: &App) -> Self {
        Self::snapshot(flow, |data| data.as_ref().map(|draft| draft.save(cx)))
    }

    fn snapshot<N>(flow: &Flow<N, ()>, read: impl Fn(&N) -> Option<DraftValue>) -> Self {
        let mut run = Self {
            steps: HashMap::with_capacity(flow.nodes().len()),
            ..Self::default()
        };
        for node in flow.nodes() {
            let operation = match node.shape {
                NodeShape::Group => continue,
                NodeShape::Reroute => Operation::Relay,
                NodeShape::Card => {
                    CATALOG
                        .iter()
                        .find(|spec| spec.name == node.kind)
                        .expect("accepted cards have a registered spec")
                        .operation
                }
            };
            run.steps.insert(
                node.id,
                Step {
                    operation,
                    status: NodeStatus::Queued,
                    outgoing: SmallVec::new(),
                },
            );
        }
        for edge in flow.edges() {
            let wire = edge.connection;
            let step = run.steps.get_mut(&wire.source.node).unwrap();
            step.outgoing.push((edge.id, wire.target.node));
        }
        // Every consumer in this catalog has one single-input socket. Seed in document
        // order, then follow edges in document order, never hash iteration order.
        for node in flow.nodes() {
            let input = Endpoint {
                node: node.id,
                role: Role::Target,
                key: 0,
            };
            if node.shape != NodeShape::Group && flow.incoming_single(input).is_none() {
                run.begin(node.id, read(&node.data), None);
            }
        }
        run.settle();
        run
    }

    fn begin(&mut self, id: NodeId, draft: Option<DraftValue>, input: Option<&Value>) {
        let step = self.steps.get_mut(&id).unwrap();
        match evaluate(step.operation, draft, input) {
            Ok(value) => {
                step.status = NodeStatus::Running;
                self.transfers.extend(step.outgoing.iter().map(|&(e, _)| e));
                self.frontier.push_back((id, value));
            }
            Err(reason) => {
                self.failure.get_or_insert(reason);
                // A single-input descendant has no other producer that could unblock it.
                let mut blocked = SmallVec::<[NodeId; 4]>::new();
                blocked.push(id);
                while let Some(id) = blocked.pop() {
                    let step = self.steps.get_mut(&id).unwrap();
                    step.status = NodeStatus::Failed;
                    self.failed += 1;
                    blocked.extend(step.outgoing.iter().map(|&(_, target)| target));
                }
            }
        }
    }

    pub(super) fn advance(&mut self) {
        if !self.active() {
            return;
        }
        // Newly enqueued steps, including sinks, stay Running until the next tick.
        for _ in 0..self.frontier.len() {
            let (id, value) = self.frontier.pop_front().unwrap();
            let step = self.steps.get_mut(&id).unwrap();
            step.status = NodeStatus::Succeeded;
            self.succeeded += 1;
            if matches!(step.operation, Operation::Log | Operation::Meter) {
                self.last_sink = Some(value);
                continue;
            }
            for (edge, target) in std::mem::take(&mut step.outgoing) {
                self.transfers.remove(&edge);
                self.begin(target, None, Some(&value));
            }
        }
        self.settle();
    }

    fn settle(&mut self) {
        // Once all reachable producers have finished, only cycles and their dependents
        // can remain queued. No additional tick can make progress.
        if !self.active() && self.succeeded + self.failed < self.steps.len() {
            self.failure.get_or_insert("cycle");
            for step in self.steps.values_mut() {
                if step.status == NodeStatus::Queued {
                    step.status = NodeStatus::Failed;
                    self.failed += 1;
                }
            }
        }
        self.update_summary();
    }

    pub(super) fn stop(&mut self) {
        if !self.active() {
            return;
        }
        self.frontier.clear();
        self.transfers.clear();
        for step in self.steps.values_mut() {
            if matches!(step.status, NodeStatus::Running | NodeStatus::Queued) {
                step.status = NodeStatus::Cancelled;
            }
        }
        self.update_summary();
    }

    pub(super) fn active(&self) -> bool {
        !self.frontier.is_empty()
    }

    pub(super) fn status(&self, id: NodeId) -> NodeStatus {
        self.steps.get(&id).map_or(NodeStatus::Idle, |s| s.status)
    }

    pub(super) fn transferring(&self, id: EdgeId) -> bool {
        self.transfers.contains(&id)
    }

    pub(super) fn summary(&self) -> &str {
        &self.summary
    }

    fn update_summary(&mut self) {
        self.summary.clear();
        let total = self.steps.len();
        if total == 0 {
            self.summary.push_str("Nothing to run");
            return;
        }
        if self.active() {
            self.summary.push_str("Running · ");
        } else if self.succeeded + self.failed < total {
            self.summary.push_str("Stopped · ");
        }
        write!(self.summary, "{}/{total} done", self.succeeded).unwrap();
        if let Some(reason) = self.failure {
            write!(self.summary, " · {} failed: {reason}", self.failed).unwrap();
        }
        match &self.last_sink {
            Some(Value::Number(n)) => write!(self.summary, " · Meter: {n}").unwrap(),
            Some(Value::Text(text)) => {
                self.summary.push_str(" · Log: ");
                let mut chars = text.chars().map(|c| if c.is_control() { ' ' } else { c });
                self.summary.extend(chars.by_ref().take(24));
                if chars.next().is_some() {
                    self.summary.push('…');
                }
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CATALOG, DraftValue, Execution};
    use crate::catalog::LOG;
    use gc_flow::NodeStatus::{Cancelled, Failed, Idle, Queued, Running, Succeeded};
    use gc_flow::{
        Connection, Edge, EdgeId, Endpoint, Flow, Handle, Node, NodeId, NodeShape, Role, Vec2,
    };

    // One-based node and edge IDs in document order. Wires are (producer, port, consumer).
    fn run<const N: usize>(
        cards: [(&str, Option<DraftValue>); N],
        wires: &[(u64, u32, u64)],
    ) -> Execution {
        let nodes = cards
            .into_iter()
            .enumerate()
            .map(|(i, (kind, data))| {
                let (shape, handles) = match kind {
                    "Group" => (NodeShape::Group, vec![]),
                    "Reroute" => {
                        let input = LOG.ports[0];
                        let output = Handle {
                            role: Role::Source,
                            single: false,
                            ..input
                        };
                        (NodeShape::Reroute, vec![input, output])
                    }
                    _ => {
                        let spec = CATALOG.iter().find(|s| s.name == kind).unwrap();
                        (NodeShape::Card, spec.ports.to_vec())
                    }
                };
                Node {
                    id: NodeId(i as u64 + 1),
                    kind: kind.into(),
                    shape,
                    handles,
                    data,
                    parent: None,
                    collapsed: false,
                    position: Vec2::ZERO,
                    size: Vec2::new(240., 180.),
                    min_size: Vec2::new(1., 1.),
                }
            })
            .collect();
        let edges = wires
            .iter()
            .enumerate()
            .map(|(i, &(source, key, target))| Edge {
                id: EdgeId(i as u64 + 1),
                connection: Connection {
                    source: Endpoint {
                        node: NodeId(source),
                        role: Role::Source,
                        key,
                    },
                    target: Endpoint {
                        node: NodeId(target),
                        role: Role::Target,
                        key: 0,
                    },
                },
                data: (),
            })
            .collect();
        Execution::snapshot(&Flow::try_new(nodes, edges).unwrap(), Clone::clone)
    }

    #[test]
    fn both_branch_ports_fan_out_and_relay_unicode_to_length() {
        let mut run = run(
            [
                ("Branch", Some(DraftValue::Text("a\u{301}界".into()))),
                ("Log", None),
                ("Reroute", None),
                ("Length", None),
                ("Meter", None),
                ("Log", None),
            ],
            &[(1, 0, 2), (1, 1, 3), (1, 0, 6), (3, 0, 4), (4, 0, 5)],
        );
        assert_eq!(run.status(NodeId(1)), Running);
        assert_eq!(run.status(NodeId(2)), Queued);
        assert!((1..=3).all(|i| run.transferring(EdgeId(i))));
        assert!(!run.transferring(EdgeId(4)));
        run.advance();
        assert_eq!(run.status(NodeId(1)), Succeeded);
        assert!((1..=3).all(|i| !run.transferring(EdgeId(i))));
        assert_eq!(run.status(NodeId(2)), Running);
        assert_eq!(run.status(NodeId(3)), Running);
        assert!(run.transferring(EdgeId(4)));
        run.advance();
        assert!(run.summary().contains("Log: a\u{301}界"));
        assert!(run.transferring(EdgeId(5)));
        run.advance();
        assert!(run.active());
        assert_eq!(run.status(NodeId(5)), Running);
        assert!(!run.transferring(EdgeId(5)));
        run.advance();
        assert!(!run.active());
        assert!((1..=6).all(|i| run.status(NodeId(i)) == Succeeded));
        assert!(run.summary().contains("Meter: 3"));
    }

    #[test]
    fn number_switch_gates_the_value_not_the_wire() {
        for (enabled, result) in [(true, "Meter: 42"), (false, "Meter: 0")] {
            let number = DraftValue::Number {
                number: 42.,
                enabled,
            };
            let mut run = run([("Meter", None), ("Number", Some(number))], &[(2, 0, 1)]);
            assert!(run.transferring(EdgeId(1)));
            run.advance();
            run.advance();
            assert_eq!(run.status(NodeId(1)), Succeeded);
            assert!(run.summary().contains(result));
        }
    }

    #[test]
    fn missing_input_fails_only_its_dependents() {
        let choice = DraftValue::Choice {
            choice: "Deploy to staging".into(),
        };
        let mut run = run(
            [
                ("Length", None),
                ("Meter", None),
                ("Choice", Some(choice)),
                ("Log", None),
            ],
            &[(1, 0, 2), (3, 0, 4)],
        );
        assert_eq!(run.status(NodeId(1)), Failed);
        assert_eq!(run.status(NodeId(2)), Failed);
        assert!(!run.transferring(EdgeId(1)));
        assert!(run.transferring(EdgeId(2)));
        run.advance();
        run.advance();
        assert!(!run.active());
        assert!(run.summary().contains("2 failed: missing input"));
        assert!(run.summary().contains("Log: Deploy to staging"));
    }

    #[test]
    fn relay_cycle_and_blocked_log_settle_without_a_tick() {
        let run = run(
            [("Reroute", None), ("Reroute", None), ("Log", None)],
            &[(1, 0, 2), (2, 0, 1), (2, 0, 3)],
        );
        assert!(!run.active());
        assert!((1..=3).all(|i| run.status(NodeId(i)) == Failed));
        assert!(run.summary().contains("3 failed: cycle"));
    }

    #[test]
    fn stop_cancels_pending_work_but_keeps_completed_steps() {
        let mut run = run(
            [
                ("Branch", Some(DraftValue::Text("text".into()))),
                ("Length", None),
                ("Meter", None),
            ],
            &[(1, 0, 2), (2, 0, 3)],
        );
        run.advance();
        assert!(run.transferring(EdgeId(2)));
        run.stop();
        run.advance();
        assert!(!run.active());
        assert!(!run.transferring(EdgeId(2)));
        assert_eq!(run.status(NodeId(1)), Succeeded);
        assert_eq!(run.status(NodeId(2)), Cancelled);
        assert_eq!(run.status(NodeId(3)), Cancelled);
        assert!(run.summary().contains("Stopped"));
    }

    #[test]
    fn groups_are_not_executable() {
        for run in [run([], &[]), run([("Group", None)], &[])] {
            assert!(!run.active());
            assert_eq!(run.status(NodeId(1)), Idle);
            assert_eq!(run.summary(), "Nothing to run");
        }
    }
}
