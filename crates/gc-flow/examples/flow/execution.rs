//! One local run. The host owns time; only `advance` crosses a frontier.

use super::catalog::{CATALOG, DraftValue, Operation};
use super::condition::decide;
use super::{Document, Draft};
use gc_flow::{
    EdgeId, Endpoint, ExecutionEngine, ExecutionRun, Flow, NodeId, NodeShape, NodeStatus, Role,
    RunEvent,
};
use gpui_kit::App;
use smallvec::SmallVec;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::{self, Write};
use std::rc::Rc;

pub(super) struct LocalEngine;

pub(super) struct Inputs<'a> {
    pub cx: &'a App,
    pub branch: &'a str,
}

impl<'a> ExecutionEngine<Option<Draft>, (), Inputs<'a>> for LocalEngine {
    fn start(&self, flow: &Document, input: &Inputs<'a>) -> Box<dyn ExecutionRun> {
        Box::new(Execution::snapshot(flow, input.branch, |data| {
            data.as_ref().map(|draft| draft.save(input.cx))
        }))
    }
}

#[derive(Clone)]
enum Value {
    // Relays and fan-out share the original, unabridged text.
    Text(Rc<String>),
    Number(f64),
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(n) => write!(f, "{n}"),
            Self::Text(text) => {
                let mut chars = text.chars();
                for c in chars.by_ref().take(24) {
                    let breaks_line = c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
                    f.write_char(if breaks_line { ' ' } else { c })?;
                }
                if chars.next().is_some() {
                    f.write_char('…')?;
                }
                Ok(())
            }
        }
    }
}

fn consume(operation: Operation, input: &Value) -> Result<Value, &'static str> {
    match (operation, input) {
        (Operation::Length, Value::Text(text)) => Ok(Value::Number(text.chars().count() as f64)),
        (Operation::Log, Value::Text(_))
        | (Operation::Meter, Value::Number(_))
        | (Operation::Relay, _) => Ok(input.clone()),
        _ => Err("wrong input type"),
    }
}

#[derive(Clone, Copy)]
struct Wire {
    id: EdgeId,
    port: u32,
    target: usize,
}

struct Step {
    id: NodeId,
    operation: Operation,
    status: NodeStatus,
    outgoing: SmallVec<[Wire; 1]>,
}

#[derive(Default)]
struct Execution {
    // Keep document order even when settling cycles or stopping a whole frontier.
    steps: Vec<Step>,
    indices: HashMap<NodeId, usize>,
    frontier: VecDeque<(usize, Value)>,
    transfers: HashSet<EdgeId>,
    tick: usize,
    events: Vec<RunEvent>,
    succeeded: usize,
    skipped: usize,
    failed: usize,
    failure: Option<&'static str>,
    last_sink: Option<Value>,
    summary: String,
}

impl Execution {
    fn snapshot<N>(
        flow: &Flow<N, ()>,
        branch: &str,
        read: impl Fn(&N) -> Option<DraftValue>,
    ) -> Self {
        let mut run = Self {
            steps: Vec::with_capacity(flow.nodes().len()),
            indices: HashMap::with_capacity(flow.nodes().len()),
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
            run.indices.insert(node.id, run.steps.len());
            run.steps.push(Step {
                id: node.id,
                operation,
                status: NodeStatus::Queued,
                outgoing: SmallVec::new(),
            });
        }
        for edge in flow.edges() {
            let wire = edge.connection;
            run.steps[run.indices[&wire.source.node]]
                .outgoing
                .push(Wire {
                    id: edge.id,
                    port: wire.source.key,
                    target: run.indices[&wire.target.node],
                });
        }

        // Every consumer has one single-input socket. Only roots need editor data;
        // snapshot the shared branch text once, and only if a predicate succeeds.
        let mut context = None;
        for node in flow.nodes() {
            let input = Endpoint {
                node: node.id,
                role: Role::Target,
                key: 0,
            };
            if node.shape == NodeShape::Group || flow.incoming_single(input).is_some() {
                continue;
            }
            let index = run.indices[&node.id];
            let output = match (run.steps[index].operation, read(&node.data)) {
                (Operation::Branch, Some(DraftValue::Text(predicate))) => {
                    decide(&predicate, branch).map(|yes| {
                        let text = context.get_or_insert_with(|| Rc::new(branch.to_owned()));
                        (Value::Text(Rc::clone(text)), u32::from(!yes))
                    })
                }
                (Operation::Text, Some(DraftValue::Choice { choice })) => {
                    Ok((Value::Text(Rc::new(choice)), 0))
                }
                (Operation::Number, Some(DraftValue::Number { number, enabled })) => {
                    Ok((Value::Number(if enabled { number.into() } else { 0. }), 0))
                }
                (Operation::Branch | Operation::Text | Operation::Number, _) => {
                    Err("missing value")
                }
                _ => Err("missing input"),
            };
            run.begin(index, output);
        }
        run.settle();
        run
    }

    fn transition(&mut self, index: usize, status: NodeStatus, detail: impl Into<String>) {
        let step = &mut self.steps[index];
        step.status = status;
        match status {
            NodeStatus::Succeeded => self.succeeded += 1,
            NodeStatus::Skipped => self.skipped += 1,
            NodeStatus::Failed => self.failed += 1,
            _ => {}
        }
        self.events.push(RunEvent {
            step: self.tick,
            node: step.id,
            status,
            detail: detail.into(),
        });
    }

    fn begin(&mut self, index: usize, output: Result<(Value, u32), &'static str>) {
        let (value, port) = match output {
            Ok(output) => output,
            Err(reason) => {
                self.failure.get_or_insert(reason);
                self.block(index, NodeStatus::Failed, reason);
                return;
            }
        };
        let detail = match self.steps[index].operation {
            Operation::Branch => format!("{}: {value}", if port == 0 { "Yes" } else { "No" }),
            Operation::Text => "Sending choice".into(),
            Operation::Number => "Sending number".into(),
            Operation::Length => "Counting characters".into(),
            Operation::Relay => "Relaying value".into(),
            Operation::Log => "Logging text".into(),
            Operation::Meter => "Reading number".into(),
        };
        self.transition(index, NodeStatus::Running, detail);
        for i in 0..self.steps[index].outgoing.len() {
            let wire = self.steps[index].outgoing[i];
            if wire.port == port {
                self.transfers.insert(wire.id);
            } else {
                let reason = if port == 0 {
                    "No path inactive"
                } else {
                    "Yes path inactive"
                };
                self.block(wire.target, NodeStatus::Skipped, reason);
            }
        }
        self.frontier.push_back((index, value));
    }

    // Single-input descendants cannot be reached by another producer. Walk iteratively
    // in wire order so a long relay chain cannot overflow the call stack.
    fn block(&mut self, root: usize, status: NodeStatus, reason: &'static str) {
        let mut pending = SmallVec::<[usize; 4]>::new();
        pending.push(root);
        while let Some(index) = pending.pop() {
            let detail = if index != root && status == NodeStatus::Failed {
                "upstream failed"
            } else {
                reason
            };
            self.transition(index, status, detail);
            pending.extend(
                self.steps[index]
                    .outgoing
                    .iter()
                    .rev()
                    .map(|wire| wire.target),
            );
        }
    }

    fn settle(&mut self) {
        // Once all reachable producers have finished, only cycles and their dependents
        // can remain queued. No additional tick can make progress.
        if !self.active() && self.succeeded + self.skipped + self.failed < self.steps.len() {
            self.failure.get_or_insert("cycle");
            for index in 0..self.steps.len() {
                if self.steps[index].status == NodeStatus::Queued {
                    self.transition(index, NodeStatus::Failed, "cycle");
                }
            }
        }
        self.update_summary();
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
        } else if self.succeeded + self.skipped + self.failed < total {
            self.summary.push_str("Stopped · ");
        }
        write!(self.summary, "{}/{total} succeeded", self.succeeded).unwrap();
        if self.skipped != 0 {
            write!(self.summary, " · {} skipped", self.skipped).unwrap();
        }
        if let Some(reason) = self.failure {
            write!(self.summary, " · {} failed: {reason}", self.failed).unwrap();
        }
        if let Some(value) = &self.last_sink {
            let name = match value {
                Value::Number(_) => "Meter",
                Value::Text(_) => "Log",
            };
            write!(self.summary, " · {name}: {value}").unwrap();
        }
    }
}

impl ExecutionRun for Execution {
    fn advance(&mut self) {
        if !self.active() {
            return;
        }
        self.tick += 1;
        // Newly enqueued steps, including sinks, stay Running until the next tick.
        for _ in 0..self.frontier.len() {
            let (index, value) = self.frontier.pop_front().unwrap();
            self.transition(index, NodeStatus::Succeeded, value.to_string());
            let step = &mut self.steps[index];
            if matches!(step.operation, Operation::Log | Operation::Meter) {
                self.last_sink = Some(value);
                continue;
            }
            for wire in std::mem::take(&mut step.outgoing) {
                // Only a transfer actually started by this producer can deliver a value.
                if self.transfers.remove(&wire.id) {
                    let output = consume(self.steps[wire.target].operation, &value);
                    self.begin(wire.target, output.map(|value| (value, 0)));
                }
            }
        }
        self.settle();
    }

    fn stop(&mut self) {
        if !self.active() {
            return;
        }
        self.tick += 1;
        self.frontier.clear();
        self.transfers.clear();
        for index in 0..self.steps.len() {
            if matches!(
                self.steps[index].status,
                NodeStatus::Running | NodeStatus::Queued
            ) {
                self.transition(index, NodeStatus::Cancelled, "Stopped");
            }
        }
        self.update_summary();
    }

    fn active(&self) -> bool {
        !self.frontier.is_empty()
    }

    fn status(&self, id: NodeId) -> NodeStatus {
        self.indices
            .get(&id)
            .map_or(NodeStatus::Idle, |&index| self.steps[index].status)
    }

    fn transferring(&self, id: EdgeId) -> bool {
        self.transfers.contains(&id)
    }

    fn summary(&self) -> &str {
        &self.summary
    }

    fn events(&self) -> &[RunEvent] {
        &self.events
    }
}

#[cfg(test)]
mod tests {
    use super::{CATALOG, DraftValue, Execution};
    use crate::catalog::LOG;
    use gc_flow::NodeStatus::{Cancelled, Failed, Idle, Queued, Running, Skipped, Succeeded};
    use gc_flow::{
        Connection, Edge, EdgeId, Endpoint, ExecutionRun, Flow, Handle, Node, NodeId, NodeShape,
        NodeStatus, Role, Vec2,
    };

    // One-based node and edge IDs in document order. Wires are (producer, port, consumer).
    fn run<const N: usize>(
        branch: &str,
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
        Execution::snapshot(&Flow::try_new(nodes, edges).unwrap(), branch, Clone::clone)
    }

    fn transitions(run: &Execution) -> Vec<(usize, u64, NodeStatus)> {
        run.events()
            .iter()
            .map(|event| (event.step, event.node.0, event.status))
            .collect()
    }

    #[test]
    fn yes_fans_out_in_wire_order_and_skips_the_entire_no_path() {
        let mut run = run(
            "main",
            [
                ("Branch", Some(DraftValue::Text("branch == main".into()))),
                ("Log", None),
                ("Reroute", None),
                ("Length", None),
                ("Meter", None),
                ("Log", None),
            ],
            &[(1, 0, 6), (1, 1, 3), (1, 0, 2), (3, 0, 4), (4, 0, 5)],
        );
        assert_eq!(run.status(NodeId(1)), Running);
        assert_eq!(run.status(NodeId(2)), Queued);
        assert!((3..=5).all(|i| run.status(NodeId(i)) == Skipped));
        assert!(run.transferring(EdgeId(1)));
        assert!(run.transferring(EdgeId(3)));
        assert!([2, 4, 5].into_iter().all(|i| !run.transferring(EdgeId(i))));
        assert_eq!(run.events()[0].detail, "Yes: main");
        run.advance();
        assert!((1..=5).all(|i| !run.transferring(EdgeId(i))));
        run.advance();
        assert!(!run.active());
        assert_eq!(run.summary(), "3/6 succeeded · 3 skipped · Log: main");
        assert_eq!(
            transitions(&run),
            [
                (0, 1, Running),
                (0, 3, Skipped),
                (0, 4, Skipped),
                (0, 5, Skipped),
                (1, 1, Succeeded),
                (1, 6, Running),
                (1, 2, Running),
                (2, 6, Succeeded),
                (2, 2, Succeeded),
            ]
        );
    }

    #[test]
    fn no_sends_the_actual_unicode_context_through_a_relay_and_fans_out() {
        let mut run = run(
            "a\u{301}界",
            [
                ("Branch", Some(DraftValue::Text("branch == main".into()))),
                ("Log", None),
                ("Reroute", None),
                ("Length", None),
                ("Meter", None),
                ("Log", None),
            ],
            &[(1, 0, 2), (1, 1, 3), (1, 1, 6), (3, 0, 4), (4, 0, 5)],
        );
        assert_eq!(run.events()[0].detail, "No: a\u{301}界");
        assert_eq!(run.status(NodeId(2)), Skipped);
        assert!(!run.transferring(EdgeId(1)));
        assert!(run.transferring(EdgeId(2)));
        assert!(run.transferring(EdgeId(3)));
        assert!(!run.transferring(EdgeId(4)));
        run.advance();
        assert!((1..=3).all(|i| !run.transferring(EdgeId(i))));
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
        assert_eq!(run.summary(), "5/6 succeeded · 1 skipped · Meter: 3");
    }

    #[test]
    fn an_unwired_decision_finishes_without_a_phantom_log_or_cycle() {
        let mut run = run(
            "main",
            [
                ("Branch", Some(DraftValue::Text("false".into()))),
                ("Log", None),
            ],
            &[(1, 0, 2)],
        );
        assert!(!run.transferring(EdgeId(1)));
        run.advance();
        assert!(!run.active());
        assert_eq!(run.summary(), "1/2 succeeded · 1 skipped");
        assert_eq!(run.status(NodeId(2)), Skipped);
    }

    #[test]
    fn invalid_predicate_fails_both_paths_without_transfers() {
        let mut run = run(
            "main",
            [
                ("Branch", Some(DraftValue::Text("branch = main".into()))),
                ("Log", None),
                ("Reroute", None),
                ("Log", None),
            ],
            &[(1, 1, 3), (1, 0, 2), (3, 0, 4)],
        );
        assert!(!run.active());
        assert!((1..=3).all(|i| !run.transferring(EdgeId(i))));
        run.advance();
        run.stop();
        assert_eq!(
            transitions(&run),
            [
                (0, 1, Failed),
                (0, 3, Failed),
                (0, 4, Failed),
                (0, 2, Failed)
            ]
        );
        let reason = &run.events()[0].detail;
        assert!(!reason.is_empty());
        assert!(run.summary().contains(&format!("4 failed: {reason}")));
        assert_eq!(run.events()[1].detail, "upstream failed");
    }

    #[test]
    fn shortening_single_line_details_does_not_shorten_the_value() {
        let mut run = run(
            "界界界界界界界界界界界界\n界界界界界界界界界界界界",
            [
                ("Branch", Some(DraftValue::Text("true".into()))),
                ("Length", None),
                ("Meter", None),
            ],
            &[(1, 0, 2), (2, 0, 3)],
        );
        run.advance();
        run.advance();
        run.advance();
        assert!(run.events()[0].detail.ends_with('…'));
        assert!(run.events().iter().all(|e| !e.detail.contains('\n')));
        assert!(run.summary().contains("Meter: 25"));
    }

    #[test]
    fn number_switch_gates_the_value_not_the_wire() {
        for (enabled, result) in [(true, "Meter: 42"), (false, "Meter: 0")] {
            let number = DraftValue::Number {
                number: 42.,
                enabled,
            };
            let mut run = run(
                "main",
                [("Meter", None), ("Number", Some(number))],
                &[(2, 0, 1)],
            );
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
            "main",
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
            "main",
            [("Reroute", None), ("Reroute", None), ("Log", None)],
            &[(1, 0, 2), (2, 0, 1), (2, 0, 3)],
        );
        assert!(!run.active());
        assert!((1..=3).all(|i| run.status(NodeId(i)) == Failed));
        assert!(run.summary().contains("3 failed: cycle"));
        assert_eq!(
            transitions(&run),
            [(0, 1, Failed), (0, 2, Failed), (0, 3, Failed)]
        );
        assert!(run.events().iter().all(|event| event.detail == "cycle"));
    }

    #[test]
    fn stop_cancels_pending_work_but_keeps_completed_steps() {
        let mut run = run(
            "main",
            [
                ("Branch", Some(DraftValue::Text("branch != dev".into()))),
                ("Length", None),
                ("Meter", None),
                ("Log", None),
            ],
            &[(1, 0, 2), (2, 0, 3), (1, 1, 4)],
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
        assert_eq!(run.status(NodeId(4)), Skipped);
        assert_eq!(run.summary(), "Stopped · 1/4 succeeded · 1 skipped");
        run.stop();
        assert_eq!(
            transitions(&run),
            [
                (0, 1, Running),
                (0, 4, Skipped),
                (1, 1, Succeeded),
                (1, 2, Running),
                (2, 2, Cancelled),
                (2, 3, Cancelled),
            ]
        );
    }

    #[test]
    fn groups_are_not_executable() {
        for run in [run("main", [], &[]), run("main", [("Group", None)], &[])] {
            assert!(!run.active());
            assert_eq!(run.status(NodeId(1)), Idle);
            assert_eq!(run.summary(), "Nothing to run");
        }
    }
}
