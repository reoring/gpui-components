//! One run owns the graph snapshot, scheduling and trace. Workers only evaluate jobs.

use super::catalog::{self, DraftValue, Operation};
use super::jobs::{Dispatch, Failure, Job, Outcome, PARALLELISM, Workers};
use super::{Document, Draft};
use gc_flow::{
    DebugCommand, EdgeId, Endpoint, ExecutionEngine, ExecutionRun, Flow, NodeId, NodePreview,
    NodeShape, NodeStatus, PluginValue, Role, RunEvent, RunPhase, Sample, Subflow,
};
use gpui_kit::App;
use smallvec::SmallVec;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};
use std::fmt::{self, Write};
use std::sync::Arc;
use std::time::{Duration, Instant};

const ATTEMPTS: usize = 3;

pub(super) struct LocalEngine;

pub(super) struct Inputs<'a> {
    pub cx: &'a App,
    pub branch: &'a str,
    pub breakpoints: &'a HashSet<NodeId>,
    pub scope: Option<&'a Subflow>,
    pub step: bool,
}

impl<'a> ExecutionEngine<Option<Draft>, (), Inputs<'a>> for LocalEngine {
    fn start(&self, flow: &Document, input: &Inputs<'a>) -> Box<dyn ExecutionRun> {
        Box::new(Execution::snapshot(
            flow,
            input.branch,
            input.breakpoints,
            input.scope,
            input.step,
            Workers::new(input.cx),
            |data| data.as_ref().map(|draft| draft.save(input.cx)),
        ))
    }
}

#[derive(Clone, Copy)]
struct Wire {
    id: EdgeId,
    source_port: u32,
    target_port: u32,
    target: usize,
}

fn single_line(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().map(|c| {
        if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') {
            ' '
        } else {
            c
        }
    })
}

struct Detail<'a>(&'a PluginValue);

impl fmt::Display for Detail<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            PluginValue::Number(n) => write!(f, "{n}"),
            PluginValue::Text(text) => {
                let mut chars = single_line(text);
                for c in chars.by_ref().take(24) {
                    f.write_char(c)?;
                }
                if chars.next().is_some() {
                    f.write_char('…')?;
                }
                Ok(())
            }
        }
    }
}

struct Step {
    id: NodeId,
    operation: Operation,
    draft: Option<DraftValue>,
    status: NodeStatus,
    breakpoint: bool,
    attempts: usize,
    outgoing: SmallVec<[Wire; 1]>,
    preview: NodePreview,
}

impl Step {
    fn name(&self) -> &'static str {
        catalog::specs()
            .find(|spec| spec.operation == self.operation)
            .map_or("Reroute", |spec| spec.name)
    }

    // A successful computation publishes its output even without a local consumer.
    // Relay and fan-out copy only the bounded observation, never the full text.
    fn record_output(&mut self, value: &PluginValue, port: u32) {
        let sample = match self.operation {
            Operation::Log | Operation::Meter => return,
            Operation::Relay => self.preview.inputs[0].1.clone(),
            _ => match value {
                PluginValue::Number(n) => Sample::Number(*n),
                PluginValue::Text(text) => Sample::Text {
                    chars: text.chars().count(),
                    text: single_line(text).take(128).collect(),
                },
            },
        };
        self.preview.outputs = match self.operation {
            Operation::Branch if port == 0 => vec![(0, sample), (1, Sample::Inactive)],
            Operation::Branch => vec![(0, Sample::Inactive), (1, sample)],
            _ => vec![(port, sample)],
        };
    }
}

struct Ready {
    index: usize,
    input: Option<PluginValue>,
}

impl Ready {
    fn source(index: usize) -> Self {
        Self { index, input: None }
    }

    fn consumer(index: usize, value: PluginValue) -> Self {
        Self {
            index,
            input: Some(value),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Drive {
    Run,
    Pause,
    Step,
    // A single step includes its own retries, never another ready operation.
    RetryStep(Instant, usize),
}

struct Execution<D> {
    workers: D,
    branch: Arc<String>,
    signalled: bool,
    pending_signals: usize,
    phase: RunPhase,
    drive: Drive,
    steps: Vec<Step>,
    indices: HashMap<NodeId, usize>,
    ready: VecDeque<Ready>,
    retries: BinaryHeap<Reverse<(Instant, usize)>>,
    batch: SmallVec<[(usize, Option<Outcome>); PARALLELISM]>,
    frontier: SmallVec<[(usize, PluginValue); PARALLELISM]>,
    transfers: HashSet<EdgeId>,
    tick: usize,
    events: Vec<RunEvent>,
    succeeded: usize,
    skipped: usize,
    failed: usize,
    failure: Option<&'static str>,
    last_sink: Option<(&'static str, PluginValue)>,
    summary: String,
}

impl<D: Dispatch> Execution<D> {
    fn snapshot<N>(
        flow: &Flow<N, ()>,
        branch: &str,
        breakpoints: &HashSet<NodeId>,
        scope: Option<&Subflow>,
        step: bool,
        workers: D,
        read: impl Fn(&N) -> Option<DraftValue>,
    ) -> Self {
        let capacity = scope.map_or(flow.nodes().len(), |scope| scope.required.len());
        let mut run = Self {
            workers,
            branch: Arc::new(branch.to_owned()),
            signalled: false,
            pending_signals: 0,
            phase: RunPhase::Computing,
            drive: if step { Drive::Step } else { Drive::Run },
            steps: Vec::with_capacity(capacity),
            indices: HashMap::with_capacity(capacity),
            ready: VecDeque::new(),
            retries: BinaryHeap::new(),
            batch: SmallVec::new(),
            frontier: SmallVec::new(),
            transfers: HashSet::new(),
            tick: 0,
            events: Vec::new(),
            succeeded: 0,
            skipped: 0,
            failed: 0,
            failure: None,
            last_sink: None,
            summary: String::new(),
        };
        for node in flow.nodes() {
            if scope.is_some_and(|scope| !scope.required.contains(&node.id)) {
                continue;
            }
            let operation = match node.shape {
                NodeShape::Group => continue,
                NodeShape::Reroute => Operation::Relay,
                NodeShape::Card => {
                    catalog::spec(&node.kind)
                        .expect("accepted cards have a registered spec")
                        .operation
                }
            };
            let index = run.steps.len();
            run.indices.insert(node.id, index);
            run.steps.push(Step {
                id: node.id,
                operation,
                // A downstream plug-in needs its own configuration even if it waits
                // on a producer or breakpoint long after the editor borrow ends.
                draft: read(&node.data),
                status: NodeStatus::Queued,
                breakpoint: breakpoints.contains(&node.id),
                attempts: 0,
                outgoing: SmallVec::new(),
                preview: NodePreview::default(),
            });
            // Consumers become ready only on delivery to their single input.
            let input = Endpoint {
                node: node.id,
                role: Role::Target,
                key: 0,
            };
            if flow.incoming_single(input).is_none() {
                run.ready.push_back(Ready::source(index));
                if operation == Operation::Signal {
                    run.pending_signals += 1;
                }
            }
        }
        for edge in flow.edges() {
            let wire = edge.connection;
            let (Some(&source), Some(&target)) = (
                run.indices.get(&wire.source.node),
                run.indices.get(&wire.target.node),
            ) else {
                continue;
            };
            run.steps[source].outgoing.push(Wire {
                id: edge.id,
                source_port: wire.source.key,
                target_port: wire.target.key,
                target,
            });
        }

        run.schedule(Instant::now());
        run.update_summary();
        run
    }

    fn next_retry(&self) -> Option<(Instant, usize)> {
        match self.drive {
            Drive::RetryStep(due, index) => Some((due, index)),
            _ => self.retries.peek().map(|entry| entry.0),
        }
    }

    // Only called at a batch boundary. Roots are ordered by the document, then
    // consumers by producer and wire order. Delayed retries occupy no worker slot.
    fn schedule(&mut self, now: Instant) {
        self.phase = RunPhase::Computing;
        if let Drive::RetryStep(due, index) = self.drive {
            if now >= due {
                self.drive = Drive::Step;
                self.submit(Ready::source(index));
            }
            return;
        }

        while let Some((due, index)) = self.next_retry()
            && now >= due
        {
            self.retries.pop();
            self.ready.push_back(Ready::source(index));
        }
        while self.batch.len() < PARALLELISM
            && let Some(next) = self.ready.front()
        {
            let index = next.index;
            let step = &self.steps[index];
            // Only the first attempt can hit a breakpoint. A paused head is the
            // one stop that Continue is allowed to bypass.
            let marked = step.breakpoint && step.attempts == 0;
            if self.drive == Drive::Pause
                || (self.drive == Drive::Run && marked && step.status != NodeStatus::Paused)
            {
                if self.batch.is_empty() {
                    self.pause(index, if marked { "Breakpoint" } else { "Paused" });
                }
                return;
            }
            let ready = self.ready.pop_front().unwrap();
            self.submit(ready);
            if self.drive == Drive::Step {
                return;
            }
        }
        if self.batch.is_empty() {
            if let Some((_, index)) = self.next_retry() {
                if self.drive == Drive::Pause {
                    self.pause(index, "Paused before retry");
                } else {
                    self.steps[index].status = NodeStatus::Retrying;
                }
            } else {
                self.finish();
            }
        }
    }

    fn pause(&mut self, index: usize, detail: &'static str) {
        self.phase = RunPhase::Paused;
        self.transition(index, NodeStatus::Paused, detail);
    }

    fn submit(&mut self, ready: Ready) {
        let index = ready.index;
        let step = &mut self.steps[index];
        step.attempts += 1;
        // The last attempt has sampled the latch; a later signal cannot change it.
        if step.operation == Operation::Signal && step.attempts == ATTEMPTS {
            self.pending_signals -= 1;
        }
        step.status = NodeStatus::Running;
        let slot = self.batch.len();
        self.batch.push((index, None));
        self.workers.submit(
            slot,
            Job {
                operation: step.operation,
                draft: step.draft.take(),
                input: ready.input,
                branch: Arc::clone(&self.branch),
                signalled: self.signalled,
            },
        );
    }

    fn advance_at(&mut self, now: Instant) {
        match self.phase {
            RunPhase::Finished | RunPhase::Paused => return,
            RunPhase::Computing if self.batch.is_empty() => {
                let (due, _) = self.next_retry().unwrap();
                if now < due {
                    return;
                }
                self.schedule(now);
            }
            RunPhase::Computing => {
                while let Some((slot, result)) = self.workers.try_recv() {
                    self.batch[slot].1 = Some(result);
                }
                if self.batch.iter().any(|(_, result)| result.is_none()) {
                    return;
                }
                self.commit(now);
            }
            RunPhase::Transferring => {
                self.tick += 1;
                self.deliver();
                self.schedule(now);
            }
        }
        self.update_summary();
    }

    fn commit(&mut self, now: Instant) {
        let stepping = self.drive == Drive::Step;
        if stepping {
            self.drive = Drive::Pause;
        }
        for (index, result) in std::mem::take(&mut self.batch) {
            let attempt = self.steps[index].attempts;
            match result.unwrap() {
                Ok((value, port)) => self.begin(index, value, port),
                Err(Failure::Permanent(reason)) => {
                    self.failure.get_or_insert(reason);
                    self.block(index, NodeStatus::Failed, reason);
                }
                Err(Failure::Transient(reason)) if attempt < ATTEMPTS => {
                    // Signal is the only transient operation. It has no draft or input.
                    let delay = Duration::from_secs(attempt as u64);
                    let due = now + delay;
                    if stepping {
                        self.drive = Drive::RetryStep(due, index);
                    } else {
                        self.retries.push(Reverse((due, index)));
                    }
                    self.transition(
                        index,
                        NodeStatus::Retrying,
                        format!("Attempt {attempt}/{ATTEMPTS}: {reason} · retry in {attempt} s"),
                    );
                }
                Err(Failure::Transient(reason)) => {
                    self.failure.get_or_insert("retries exhausted");
                    self.block(
                        index,
                        NodeStatus::Failed,
                        &format!("Attempt {attempt}/{ATTEMPTS}: retries exhausted · {reason}"),
                    );
                }
            }
        }
        if self.frontier.is_empty() {
            self.tick += 1;
            self.schedule(now);
        } else {
            self.phase = RunPhase::Transferring;
        }
    }

    fn transition(&mut self, index: usize, status: NodeStatus, detail: impl Into<String>) {
        let step = &mut self.steps[index];
        step.status = status;
        // Skipped, cyclic and cancelled steps may never have dispatched their draft.
        if matches!(
            status,
            NodeStatus::Skipped | NodeStatus::Failed | NodeStatus::Cancelled
        ) {
            step.draft = None;
        }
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

    fn begin(&mut self, index: usize, value: PluginValue, port: u32) {
        let step = &mut self.steps[index];
        step.record_output(&value, port);
        let detail = match step.operation {
            Operation::Branch => {
                format!(
                    "{}: {}",
                    if port == 0 { "Yes" } else { "No" },
                    Detail(&value)
                )
            }
            Operation::Plugin(kind) => format!("{kind}: {}", Detail(&value)),
            Operation::Signal if step.attempts > 1 => {
                format!("Recovered on attempt {}/{ATTEMPTS}", step.attempts)
            }
            Operation::Signal => format!("Signal received on attempt 1/{ATTEMPTS}"),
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
            if wire.source_port == port {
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
        self.frontier.push((index, value));
    }

    fn deliver(&mut self) {
        for (index, value) in std::mem::take(&mut self.frontier) {
            self.transition(index, NodeStatus::Succeeded, Detail(&value).to_string());
            let step = &mut self.steps[index];
            if matches!(step.operation, Operation::Log | Operation::Meter) {
                self.last_sink = Some((step.name(), value));
                continue;
            }
            let mut selected = std::mem::take(&mut step.outgoing)
                .into_iter()
                .filter(|wire| self.transfers.contains(&wire.id));
            if let Some(last) = selected.next_back() {
                // All selected wires share one output. Only delivery, not the start
                // of an animation, makes an input observable at the destination.
                let output = step
                    .preview
                    .outputs
                    .iter()
                    .position(|(key, _)| *key == last.source_port)
                    .unwrap();
                let mut receive = |wire: Wire, value| {
                    let sample = self.steps[index].preview.outputs[output].1.clone();
                    self.steps[wire.target].preview.inputs = vec![(wire.target_port, sample)];
                    self.ready.push_back(Ready::consumer(wire.target, value));
                };
                for wire in selected {
                    receive(wire, value.clone());
                }
                receive(last, value);
            }
        }
        self.transfers.clear();
    }

    // Single-input descendants cannot be reached by another producer. Walk iteratively
    // in wire order so a long relay chain cannot overflow the call stack.
    fn block(&mut self, root: usize, status: NodeStatus, reason: &str) {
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

    fn finish(&mut self) {
        self.phase = RunPhase::Finished;
        // Once all reachable producers have finished, only cycles and their dependents
        // can remain queued. No additional tick can make progress.
        if self.succeeded + self.skipped + self.failed < self.steps.len() {
            self.failure.get_or_insert("cycle");
            for index in 0..self.steps.len() {
                if self.steps[index].status == NodeStatus::Queued {
                    self.transition(index, NodeStatus::Failed, "cycle");
                }
            }
        }
    }

    fn update_summary(&mut self) {
        self.summary.clear();
        let total = self.steps.len();
        if total == 0 {
            self.summary.push_str("Nothing to run");
            return;
        }
        if self.phase == RunPhase::Paused {
            let index = self
                .ready
                .front()
                .map_or_else(|| self.next_retry().unwrap().1, |ready| ready.index);
            let step = &self.steps[index];
            write!(self.summary, "Paused · {} #{} · ", step.name(), step.id.0).unwrap();
        } else if self.phase == RunPhase::Computing && self.batch.is_empty() {
            self.summary.push_str("Retrying · ");
        } else if self.active() {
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
        if let Some((name, value)) = &self.last_sink {
            write!(self.summary, " · {name}: {}", Detail(value)).unwrap();
        }
    }
}

impl<D: Dispatch> ExecutionRun for Execution<D> {
    fn phase(&self) -> RunPhase {
        self.phase
    }

    fn control(&mut self, command: DebugCommand) -> bool {
        if !self.active() {
            return false;
        }
        match command {
            DebugCommand::Breakpoint(id, enabled) => {
                let Some(&index) = self.indices.get(&id) else {
                    return false;
                };
                self.steps[index].breakpoint = enabled;
            }
            DebugCommand::Signal if self.awaiting_signal() => self.signalled = true,
            DebugCommand::Pause if self.phase != RunPhase::Paused && self.drive != Drive::Pause => {
                if let Drive::RetryStep(due, index) = self.drive {
                    self.retries.push(Reverse((due, index)));
                }
                self.drive = Drive::Pause;
                if self.phase == RunPhase::Computing && self.batch.is_empty() {
                    self.schedule(Instant::now());
                    self.update_summary();
                }
            }
            DebugCommand::Continue | DebugCommand::Step if self.phase == RunPhase::Paused => {
                self.drive = if command == DebugCommand::Step {
                    Drive::Step
                } else {
                    Drive::Run
                };
                self.schedule(Instant::now());
                self.update_summary();
            }
            _ => return false,
        }
        true
    }

    fn awaiting_signal(&self) -> bool {
        self.active() && !self.signalled && self.pending_signals > 0
    }

    fn advance(&mut self) {
        self.advance_at(Instant::now());
    }

    fn stop(&mut self) {
        if !self.active() {
            return;
        }
        self.workers.cancel();
        self.phase = RunPhase::Finished;
        self.drive = Drive::Run;
        self.tick += 1;
        self.ready.clear();
        self.retries.clear();
        self.batch.clear();
        self.frontier.clear();
        self.transfers.clear();
        for index in 0..self.steps.len() {
            if matches!(
                self.steps[index].status,
                NodeStatus::Running
                    | NodeStatus::Queued
                    | NodeStatus::Paused
                    | NodeStatus::Retrying
            ) {
                self.transition(index, NodeStatus::Cancelled, "Stopped");
            }
        }
        self.update_summary();
    }

    fn active(&self) -> bool {
        self.phase != RunPhase::Finished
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

    fn preview(&self, id: NodeId) -> Option<&NodePreview> {
        let preview = &self.steps[*self.indices.get(&id)?].preview;
        (!preview.inputs.is_empty() || !preview.outputs.is_empty()).then_some(preview)
    }
}

#[cfg(test)]
mod tests {
    use super::{DraftValue, Execution};
    use crate::catalog::{self, LOG};
    use crate::jobs::{Dispatch, Job, Outcome, evaluate};
    use crate::plugins;
    use crate::timeline::{Outcome as RunOutcome, Timeline};
    use gc_flow::DebugCommand::{Breakpoint, Continue, Pause, Signal, Step};
    use gc_flow::NodeStatus::{
        Cancelled, Failed, Idle, Paused, Queued, Retrying, Running, Skipped, Succeeded,
    };
    use gc_flow::{
        Connection, Edge, EdgeId, Endpoint, ExecutionRun, Flow, Handle, Node, NodeId, NodeShape,
        NodeStatus, Role, RunPhase, Sample, Vec2,
    };
    use serde_json::{Value, json};
    use std::time::{Duration, Instant};

    // Deliver real evaluations in reverse order, optionally holding the first jobs
    // behind a barrier. Leave pending results available after cancellation.
    #[derive(Default)]
    struct Manual {
        pending: Vec<(usize, Job)>,
        hold: usize,
        cancelled: bool,
    }

    impl Dispatch for Manual {
        fn submit(&mut self, slot: usize, job: Job) {
            self.pending.push((slot, job));
        }

        fn try_recv(&mut self) -> Option<(usize, Outcome)> {
            if self.pending.len() <= self.hold {
                return None;
            }
            let (slot, job) = self.pending.pop().unwrap();
            Some((slot, evaluate(job)))
        }

        fn cancel(&mut self) {
            self.cancelled = true;
        }
    }

    type Run = Execution<Manual>;

    // One-based node and edge IDs in document order. Wires are (producer, port, consumer).
    fn start<const N: usize>(
        branch: &str,
        cards: [(&str, Option<DraftValue>); N],
        wires: &[(u64, u32, u64)],
        marks: &[u64],
        step: bool,
    ) -> Run {
        Execution::snapshot(
            &document(cards, wires, &[]),
            branch,
            &marks.iter().copied().map(NodeId).collect(),
            None,
            step,
            Manual::default(),
            Clone::clone,
        )
    }

    fn document<const N: usize>(
        cards: [(&str, Option<DraftValue>); N],
        wires: &[(u64, u32, u64)],
        parents: &[(u64, u64)],
    ) -> Flow<Option<DraftValue>, ()> {
        let mut nodes: Vec<_> = cards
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
                    _ => (NodeShape::Card, catalog::spec(kind).unwrap().ports.to_vec()),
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
        for &(child, parent) in parents {
            nodes[child as usize - 1].parent = Some(NodeId(parent));
        }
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
        Flow::try_new(nodes, edges).unwrap()
    }

    // Reach the first presentation boundary, then each subsequent boundary.
    fn run<const N: usize>(
        branch: &str,
        cards: [(&str, Option<DraftValue>); N],
        wires: &[(u64, u32, u64)],
    ) -> Run {
        let mut run = start(branch, cards, wires, &[], false);
        run.advance();
        run
    }

    fn transfer(run: &mut Run) {
        assert_eq!(run.phase(), RunPhase::Transferring);
        run.advance();
        if run.phase() == RunPhase::Computing {
            run.advance();
        }
    }

    fn transitions(run: &Run) -> Vec<(usize, u64, NodeStatus)> {
        run.events()
            .iter()
            .map(|event| (event.step, event.node.0, event.status))
            .collect()
    }

    #[test]
    fn group_imports_shared_producers_and_exposes_exports_without_running_consumers() {
        let flow = document(
            [
                ("Group", None),
                ("Group", None),
                yes(),
                ("Reroute", None),
                ("Length", None),
                ("Log", None),
                ("Meter", None),
                ("Length", None), // unrelated missing input
                ("Signal", None),
                ("Log", None),
                (
                    "Number",
                    Some(DraftValue::Number {
                        number: 42.,
                        enabled: true,
                    }),
                ),
                ("Log", None),
            ],
            &[
                (3, 0, 4),
                (4, 0, 5),
                (3, 1, 6),
                (5, 0, 7),
                (3, 0, 10),
                (4, 0, 12),
            ],
            &[(2, 1), (5, 2), (6, 1), (11, 2), (12, 2)],
        );
        let scope = flow.subflow(NodeId(1)).unwrap();
        let branch = format!("{}終", "界".repeat(128));
        let text = Sample::Text {
            text: "界".repeat(128),
            chars: 129,
        };
        let mut run = Execution::snapshot(
            &flow,
            &branch,
            &[5, 6, 8].map(NodeId).into(),
            Some(&scope),
            false,
            Manual::default(),
            Clone::clone,
        );
        assert!(!run.awaiting_signal());
        assert!(!run.control(Breakpoint(NodeId(7), true)));
        assert!(run.preview(NodeId(3)).is_none());
        run.advance();
        assert!(run.transferring(EdgeId(1)));
        assert!(!run.transferring(EdgeId(5)));
        assert_eq!(run.status(NodeId(6)), Skipped);
        assert!(run.preview(NodeId(6)).is_none());
        assert!(run.preview(NodeId(4)).is_none());
        assert_eq!(
            run.preview(NodeId(3)).unwrap().outputs,
            [(0, text.clone()), (1, Sample::Inactive)]
        );
        assert_eq!(
            run.preview(NodeId(11)).unwrap().outputs,
            [(0, Sample::Number(42.))]
        );

        transfer(&mut run);
        let relay = run.preview(NodeId(4)).unwrap();
        assert_eq!(relay.inputs, [(0, text.clone())]);
        assert_eq!(relay.outputs, relay.inputs);
        assert!(run.preview(NodeId(5)).is_none());
        run.advance();
        assert_eq!(run.status(NodeId(5)), Paused);
        let length = run.preview(NodeId(5)).unwrap();
        assert_eq!(length.inputs, [(0, text.clone())]);
        assert!(length.outputs.is_empty());
        assert!(run.control(Step));
        run.advance();
        assert!(!run.transferring(EdgeId(4)));
        assert_eq!(
            run.preview(NodeId(5)).unwrap().outputs,
            [(0, Sample::Number(129.))]
        );
        run.advance();
        assert_eq!(run.status(NodeId(12)), Paused);
        assert!(run.control(Continue));
        run.advance();
        run.advance();
        assert!(!run.active());
        assert!(
            run.summary()
                .starts_with("5/6 succeeded · 1 skipped · Log: ")
        );
        let log = run.preview(NodeId(12)).unwrap();
        assert_eq!(log.inputs, [(0, text)]);
        assert!(log.outputs.is_empty());
        for id in [1, 2, 7, 8, 9, 10].map(NodeId) {
            assert_eq!(run.status(id), Idle);
            assert!(run.preview(id).is_none());
        }
        assert!(
            run.events()
                .iter()
                .all(|e| scope.required.contains(&e.node))
        );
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
        transfer(&mut run);
        assert!((1..=5).all(|i| !run.transferring(EdgeId(i))));
        transfer(&mut run);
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
        let text = Sample::Text {
            text: "a\u{301}界".into(),
            chars: 3,
        };
        assert_eq!(
            run.preview(NodeId(1)).unwrap().outputs,
            [(0, Sample::Inactive), (1, text.clone())]
        );
        assert!(run.preview(NodeId(2)).is_none());
        assert_eq!(run.status(NodeId(2)), Skipped);
        assert!(!run.transferring(EdgeId(1)));
        assert!(run.transferring(EdgeId(2)));
        assert!(run.transferring(EdgeId(3)));
        assert!(!run.transferring(EdgeId(4)));
        transfer(&mut run);
        assert!((1..=3).all(|i| !run.transferring(EdgeId(i))));
        assert_eq!(run.status(NodeId(3)), Running);
        assert!(run.transferring(EdgeId(4)));
        transfer(&mut run);
        assert!(run.summary().contains("Log: a\u{301}界"));
        assert!(run.transferring(EdgeId(5)));
        transfer(&mut run);
        assert!(run.active());
        assert_eq!(run.status(NodeId(5)), Running);
        assert!(!run.transferring(EdgeId(5)));
        transfer(&mut run);
        assert!(!run.active());
        assert_eq!(run.summary(), "5/6 succeeded · 1 skipped · Meter: 3");
        assert_eq!(run.preview(NodeId(3)).unwrap().inputs, [(0, text.clone())]);
        assert_eq!(run.preview(NodeId(6)).unwrap().inputs, [(0, text)]);
        let meter = run.preview(NodeId(5)).unwrap();
        assert_eq!(meter.inputs, [(0, Sample::Number(3.))]);
        assert!(meter.outputs.is_empty());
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
        assert!((1..=4).all(|id| run.preview(NodeId(id)).is_none()));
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
        transfer(&mut run);
        transfer(&mut run);
        transfer(&mut run);
        assert!(run.events()[0].detail.ends_with('…'));
        assert_eq!(
            run.preview(NodeId(2)).unwrap().inputs,
            [(
                0,
                Sample::Text {
                    text: format!("{} {}", "界".repeat(12), "界".repeat(12)),
                    chars: 25,
                }
            )]
        );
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
            transfer(&mut run);
            transfer(&mut run);
            assert_eq!(run.status(NodeId(1)), Succeeded);
            assert!(run.summary().contains(result));
        }
    }

    fn plugin(kind: &'static str, config: Value) -> (&'static str, Option<DraftValue>) {
        let (plugin, spec) = plugins::registry().get(kind).unwrap();
        let draft = DraftValue::Plugin {
            plugin: plugin.kind.into(),
            version: plugin.version,
            config,
        };
        (spec.name, Some(draft))
    }

    #[test]
    fn paused_scale_uses_its_snapshot_and_format_delivers_text_to_log_and_history() {
        let flow = document(
            [
                (
                    "Number",
                    Some(DraftValue::Number {
                        number: 7.,
                        enabled: true,
                    }),
                ),
                plugin("Scale", json!({"factor": 0.5})),
                plugin("Format", Value::Null),
                ("Log", None),
            ],
            &[(1, 0, 2), (2, 0, 3), (3, 0, 4)],
            &[],
        );
        let mut history = Timeline::default();
        history.begin(&flow, 0, "main", None);
        let mut run = Execution::snapshot(
            &flow,
            "main",
            &[NodeId(2)].into(),
            None,
            false,
            Manual::default(),
            Clone::clone,
        );
        drop(flow);
        run.advance();
        transfer(&mut run);
        assert!(run.summary().starts_with("Paused · Scale #2 · "));
        let scale = run.preview(NodeId(2)).unwrap();
        assert_eq!(scale.inputs, [(0, Sample::Number(7.))]);
        assert!(scale.outputs.is_empty());
        history.sync(Some(&run));

        assert!(run.control(Step));
        run.advance();
        assert!(run.transferring(EdgeId(2)));
        assert_eq!(
            run.preview(NodeId(2)).unwrap().outputs,
            [(0, Sample::Number(3.5))]
        );
        assert!(run.preview(NodeId(3)).is_none());
        transfer(&mut run);
        assert!(run.summary().starts_with("Paused · Format #3 · "));
        assert!(run.control(Continue));
        run.advance();
        transfer(&mut run);
        transfer(&mut run);
        assert_eq!(run.summary(), "4/4 succeeded · Log: 3.5");
        history.sync(Some(&run));
        let saved = history.get(1).unwrap();
        assert_eq!(saved.outcome, RunOutcome::Completed);
        let format = &saved.nodes[&NodeId(3)].preview;
        assert_eq!(format.inputs, [(0, Sample::Number(3.5))]);
        assert_eq!(
            format.outputs,
            [(
                0,
                Sample::Text {
                    text: "3.5".into(),
                    chars: 3
                }
            )]
        );
        assert_eq!(saved.nodes[&NodeId(4)].preview.inputs, format.outputs);
        assert!(saved.events.iter().any(|event| {
            event.node == NodeId(3) && event.status == Succeeded && event.detail == "3.5"
        }));
    }

    #[test]
    fn invalid_parse_fails_permanently_without_blocking_an_independent_sink() {
        for literal in ["bad literal", "NaN", "1e999"] {
            let mut run = run(
                literal,
                [
                    yes(),
                    plugin("Parse", Value::Null),
                    ("Meter", None),
                    (
                        "Number",
                        Some(DraftValue::Number {
                            number: 9.,
                            enabled: true,
                        }),
                    ),
                    ("Meter", None),
                ],
                &[(1, 0, 2), (2, 0, 3), (4, 0, 5)],
            );
            transfer(&mut run);
            assert_eq!(run.status(NodeId(2)), Failed);
            assert_eq!(run.status(NodeId(3)), Failed);
            assert!(!run.transferring(EdgeId(2)));
            let parse = run.preview(NodeId(2)).unwrap();
            assert_eq!(parse.inputs, run.preview(NodeId(1)).unwrap().outputs[..1]);
            assert!(parse.outputs.is_empty());
            assert!(run.preview(NodeId(3)).is_none());
            transfer(&mut run);
            assert_eq!(run.phase(), RunPhase::Finished);
            assert_eq!(run.status(NodeId(5)), Succeeded);
            let reason = &run
                .events()
                .iter()
                .find(|e| e.node == NodeId(2))
                .unwrap()
                .detail;
            assert!(!reason.is_empty());
            assert_eq!(
                run.summary(),
                format!("3/5 succeeded · 2 failed: {reason} · Meter: 9")
            );
        }
    }

    #[test]
    fn scoped_parse_preserves_zero_and_skips_inactive_and_external_consumers() {
        let flow = document(
            [
                ("Group", None),
                yes(),
                plugin("Parse", Value::Null),
                ("Meter", None),
                plugin("Parse", Value::Null),
                ("Meter", None),
                plugin("Parse", Value::Null),
            ],
            &[(2, 0, 3), (3, 0, 4), (2, 1, 5), (5, 0, 6), (2, 0, 7)],
            &[(3, 1), (4, 1), (5, 1), (6, 1)],
        );
        let scope = flow.subflow(NodeId(1)).unwrap();
        let mut run = Execution::snapshot(
            &flow,
            " 0 ",
            &[NodeId(5)].into(),
            Some(&scope),
            false,
            Manual::default(),
            Clone::clone,
        );
        run.advance();
        assert!(!run.transferring(EdgeId(5)));
        transfer(&mut run);
        assert_eq!(
            run.preview(NodeId(3)).unwrap().outputs,
            [(0, Sample::Number(0.))]
        );
        transfer(&mut run);
        transfer(&mut run);
        assert_eq!(run.summary(), "3/5 succeeded · 2 skipped · Meter: 0");
        assert_eq!(run.status(NodeId(5)), Skipped);
        assert_eq!(run.status(NodeId(6)), Skipped);
        assert_eq!(run.status(NodeId(7)), Idle);
        assert!((5..=7).all(|id| run.preview(NodeId(id)).is_none()));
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
        transfer(&mut run);
        transfer(&mut run);
        assert!(!run.active());
        assert!(run.summary().contains("2 failed: missing input"));
        assert!(run.preview(NodeId(1)).is_none());
        assert!(run.preview(NodeId(2)).is_none());
        assert_eq!(
            run.preview(NodeId(3)).unwrap().outputs,
            [(
                0,
                Sample::Text {
                    text: "Deploy to staging".into(),
                    chars: 17,
                }
            )]
        );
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
        transfer(&mut run);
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
        assert_eq!(
            run.preview(NodeId(2)).unwrap().outputs,
            [(0, Sample::Number(4.))]
        );
        assert!(run.preview(NodeId(3)).is_none());
        assert!(run.preview(NodeId(4)).is_none());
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

    fn yes() -> (&'static str, Option<DraftValue>) {
        ("Branch", Some(DraftValue::Text("true".into())))
    }

    #[test]
    fn four_overlapping_jobs_commit_in_graph_order_before_the_next_batch() {
        let mut run = start(
            "main",
            [yes(), yes(), yes(), yes(), yes(), ("Log", None)],
            &[(1, 0, 6)],
            &[],
            false,
        );
        assert_eq!(run.phase(), RunPhase::Computing);
        assert_eq!(run.workers.pending.len(), 4);
        assert_eq!(run.status(NodeId(5)), Queued);
        run.workers.hold = 1;
        run.advance();
        assert_eq!(run.workers.pending.len(), 1);
        assert!(!run.transferring(EdgeId(1)));
        assert_eq!(run.phase(), RunPhase::Computing);
        assert!(run.events().is_empty());
        assert!((1..=6).all(|id| run.preview(NodeId(id)).is_none()));
        run.workers.hold = 0;
        run.advance();
        assert_eq!(run.phase(), RunPhase::Transferring);
        assert_eq!(
            transitions(&run),
            [
                (0, 1, Running),
                (0, 2, Running),
                (0, 3, Running),
                (0, 4, Running)
            ]
        );
        assert!(run.transferring(EdgeId(1)));
        assert!(run.workers.pending.is_empty());
        assert_eq!(run.status(NodeId(6)), Queued);
        run.advance();
        assert_eq!(run.workers.pending.len(), 2);
        run.advance();
        run.advance();
        assert_eq!(run.summary(), "6/6 succeeded · Log: main");
        assert_eq!(
            &transitions(&run)[4..],
            [
                (1, 1, Succeeded),
                (1, 2, Succeeded),
                (1, 3, Succeeded),
                (1, 4, Succeeded),
                (1, 5, Running),
                (1, 6, Running),
                (2, 5, Succeeded),
                (2, 6, Succeeded)
            ]
        );
    }

    #[test]
    fn continue_bypasses_only_the_head_breakpoint_and_never_breaks_on_skipped_nodes() {
        let mut run = start(
            "main",
            [yes(), ("Log", None), ("Log", None), ("Log", None)],
            &[(1, 1, 2), (1, 0, 3), (1, 0, 4)],
            &[1, 2, 3],
            false,
        );
        assert_eq!(run.phase(), RunPhase::Paused);
        assert!(run.active());
        assert!(run.workers.pending.is_empty());
        assert_eq!(run.status(NodeId(1)), Paused);
        assert!(run.summary().starts_with("Paused · Branch #1 · "));
        assert!(!run.control(Pause));
        assert!(run.control(Continue));
        assert!(!run.control(Continue));
        assert!(run.control(Breakpoint(NodeId(4), true)));
        run.advance();
        assert_eq!(run.status(NodeId(2)), Skipped);
        assert!(!run.transferring(EdgeId(1)));
        run.advance();
        assert_eq!(run.status(NodeId(3)), Paused);
        assert!(run.summary().starts_with("Paused · Log #3 · "));
        assert_eq!(run.status(NodeId(4)), Queued);
        assert!(run.control(Continue));
        assert_eq!(run.workers.pending.len(), 1);
        run.advance();
        run.advance();
        assert_eq!(run.status(NodeId(4)), Paused);
        assert!(run.control(Continue));
        run.advance();
        run.advance();
        assert_eq!(run.summary(), "3/4 succeeded · 1 skipped · Log: main");
        assert_eq!(
            transitions(&run),
            [
                (0, 1, Paused),
                (0, 1, Running),
                (0, 2, Skipped),
                (1, 1, Succeeded),
                (1, 3, Paused),
                (1, 3, Running),
                (2, 3, Succeeded),
                (2, 4, Paused),
                (2, 4, Running),
                (3, 4, Succeeded)
            ]
        );
    }

    #[test]
    fn step_from_idle_and_paused_executes_one_ready_operation_then_continue_drains() {
        let mut run = start("main", [yes(), yes(), yes(), yes()], &[], &[1, 2], true);
        assert_eq!(run.workers.pending.len(), 1);
        assert_eq!(run.status(NodeId(1)), Running);
        assert!(!run.control(Step));
        run.advance();
        run.advance();
        assert_eq!(run.status(NodeId(1)), Succeeded);
        assert_eq!(run.status(NodeId(2)), Paused);
        assert!(run.control(Step));
        assert_eq!(run.workers.pending.len(), 1);
        run.advance();
        run.advance();
        assert_eq!(run.status(NodeId(2)), Succeeded);
        assert_eq!(run.status(NodeId(3)), Paused);
        assert!(run.control(Continue));
        assert_eq!(run.workers.pending.len(), 2);
        run.advance();
        run.advance();
        assert_eq!(run.summary(), "4/4 succeeded");
    }

    #[test]
    fn pause_during_computation_or_transfer_drains_the_batch_but_not_its_consumers() {
        for during_transfer in [false, true] {
            let mut run = start(
                "main",
                [yes(), yes(), ("Log", None)],
                &[(1, 0, 3)],
                &[],
                false,
            );
            if during_transfer {
                run.advance();
            }
            assert!(run.control(Pause));
            if !during_transfer {
                run.advance();
            }
            assert_eq!(run.phase(), RunPhase::Transferring);
            assert!(run.transferring(EdgeId(1)));
            run.advance();
            assert_eq!(run.phase(), RunPhase::Paused);
            assert!(run.workers.pending.is_empty());
            assert_eq!(run.status(NodeId(1)), Succeeded);
            assert_eq!(run.status(NodeId(2)), Succeeded);
            assert_eq!(run.status(NodeId(3)), Paused);
            assert!(!run.transferring(EdgeId(1)));
            assert!(run.control(Step));
            run.advance();
            run.advance();
            assert_eq!(run.phase(), RunPhase::Finished);
            assert_eq!(run.summary(), "3/3 succeeded · Log: main");
        }
    }

    #[test]
    fn a_waiting_signal_does_not_hold_up_an_independent_path() {
        let mut run = start(
            "feature",
            [("Signal", None), yes(), ("Log", None), ("Log", None)],
            &[(1, 0, 3), (2, 0, 4)],
            &[],
            false,
        );
        let now = Instant::now();
        run.advance_at(now);
        assert_eq!(run.status(NodeId(1)), Retrying);
        assert!(run.preview(NodeId(1)).is_none());
        assert!(!run.transferring(EdgeId(1)));
        assert!(run.transferring(EdgeId(2)));
        run.advance_at(now);
        run.advance_at(now);
        run.advance_at(now);
        assert_eq!(run.status(NodeId(4)), Succeeded);
        assert_eq!(run.status(NodeId(3)), Queued);
        assert!(run.awaiting_signal());
        assert!(run.control(Signal));
        assert!(!run.control(Signal));
        let retry = now + Duration::from_secs(1);
        run.advance_at(retry - Duration::from_millis(1));
        assert!(run.workers.pending.is_empty());
        run.advance_at(retry);
        assert_eq!(run.workers.pending.len(), 1);
        run.advance_at(retry);
        assert!(run.transferring(EdgeId(1)));
        assert_eq!(
            run.events().last().unwrap().detail,
            "Recovered on attempt 2/3"
        );
        let output = run.preview(NodeId(1)).unwrap();
        assert_eq!(
            output.outputs,
            [(
                0,
                Sample::Text {
                    text: "feature".into(),
                    chars: 7,
                }
            )]
        );
        assert!(run.preview(NodeId(3)).is_none());
        run.advance_at(retry);
        run.advance_at(retry);
        run.advance_at(retry);
        assert_eq!(run.summary(), "4/4 succeeded · Log: feature");
        assert_eq!(
            run.preview(NodeId(3)).unwrap().inputs,
            run.preview(NodeId(1)).unwrap().outputs
        );
        assert!(!run.awaiting_signal());
    }

    #[test]
    fn a_single_step_includes_both_backoffs_but_not_another_ready_signal() {
        let mut run = start(
            "release",
            [("Signal", None), ("Signal", None), ("Log", None)],
            &[(1, 0, 3)],
            &[1],
            true,
        );
        let first = Instant::now();
        let second = first + Duration::from_secs(1);
        let third = second + Duration::from_secs(2);
        run.advance_at(first);
        assert_eq!(run.status(NodeId(1)), Retrying);
        assert_eq!(run.status(NodeId(2)), Queued);
        run.advance_at(second);
        run.advance_at(second);
        assert_eq!(run.status(NodeId(1)), Retrying);
        assert!(run.control(Signal));
        run.advance_at(third - Duration::from_millis(1));
        assert!(run.workers.pending.is_empty());
        run.advance_at(third);
        assert_eq!(run.workers.pending.len(), 1);
        run.advance_at(third);
        assert_eq!(
            run.events().last().unwrap().detail,
            "Recovered on attempt 3/3"
        );
        run.advance_at(third);
        assert_eq!(run.phase(), RunPhase::Paused);
        assert_eq!(run.status(NodeId(2)), Paused);
        assert_eq!(run.status(NodeId(3)), Queued);
        assert!(run.control(Continue));
        run.advance_at(third);
        run.advance_at(third);
        assert_eq!(run.summary(), "3/3 succeeded · Log: release");
    }

    #[test]
    fn signal_exhaustion_is_terminal_and_propagates_without_a_transfer() {
        let mut run = start(
            "main",
            [("Signal", None), ("Log", None)],
            &[(1, 0, 2)],
            &[],
            false,
        );
        let first = Instant::now();
        let second = first + Duration::from_secs(1);
        let third = second + Duration::from_secs(2);
        run.advance_at(first);
        run.advance_at(second);
        run.advance_at(second);
        run.advance_at(third - Duration::from_millis(1));
        assert!(run.workers.pending.is_empty());
        assert!(run.awaiting_signal());
        run.advance_at(third);
        run.advance_at(third);
        assert_eq!(run.phase(), RunPhase::Finished);
        assert!(!run.transferring(EdgeId(1)));
        assert!(!run.control(Signal));
        assert_eq!(
            transitions(&run),
            [
                (0, 1, Retrying),
                (1, 1, Retrying),
                (2, 1, Failed),
                (2, 2, Failed)
            ]
        );
        assert!(run.events()[0].detail.contains("retry in 1 s"));
        assert!(run.events()[1].detail.contains("retry in 2 s"));
        assert!(run.events()[2].detail.contains("retries exhausted"));
        assert_eq!(run.events()[3].detail, "upstream failed");
        assert_eq!(run.summary(), "0/2 succeeded · 2 failed: retries exhausted");
        assert!(run.preview(NodeId(1)).is_none());
        assert!(run.preview(NodeId(2)).is_none());
    }

    #[test]
    fn stop_retires_computing_waiting_and_paused_runs_even_if_results_arrive_late() {
        let cards = [("Signal", None), ("Log", None)];
        let wires = [(1, 0, 2)];
        let mut computing = start("old", cards.clone(), &wires, &[], false);
        assert!(computing.control(Signal));
        let mut waiting = start("main", cards.clone(), &wires, &[], false);
        waiting.advance();
        assert_eq!(waiting.status(NodeId(1)), Retrying);
        let paused = start("main", cards.clone(), &wires, &[1], false);
        assert_eq!(paused.phase(), RunPhase::Paused);
        for mut run in [computing, waiting, paused] {
            run.stop();
            assert!(run.workers.cancelled);
            assert_eq!(run.phase(), RunPhase::Finished);
            assert_eq!(run.status(NodeId(1)), Cancelled);
            assert_eq!(run.status(NodeId(2)), Cancelled);
            assert!(!run.awaiting_signal());
            assert!(!run.control(Continue));
            let log = run.events().to_vec();
            let pending = run.workers.pending.len();
            run.advance_at(Instant::now() + Duration::from_secs(10));
            run.stop();
            assert_eq!(run.events(), log);
            assert_eq!(run.workers.pending.len(), pending);
            assert!(!run.transferring(EdgeId(1)));
            assert!(run.preview(NodeId(1)).is_none());
            assert!(run.preview(NodeId(2)).is_none());
        }
        let fresh = run("new", cards, &wires);
        assert!(fresh.awaiting_signal());
        assert_eq!(fresh.status(NodeId(1)), Retrying);
    }

    #[test]
    fn signal_can_be_sent_before_dispatch_or_while_paused_in_backoff() {
        let mut run = start("main", [("Signal", None)], &[], &[1], false);
        assert!(run.control(Signal));
        assert!(run.control(Continue));
        run.advance();
        run.advance();
        assert_eq!(run.summary(), "1/1 succeeded");

        let mut run = start("main", [("Signal", None)], &[], &[], false);
        let first = Instant::now();
        run.advance_at(first);
        assert!(run.control(Pause));
        assert_eq!(run.status(NodeId(1)), Paused);
        assert!(run.summary().starts_with("Paused · Signal #1 · "));
        let due = first + Duration::from_secs(1);
        run.advance_at(due);
        assert!(run.workers.pending.is_empty());
        assert!(run.control(Signal));
        assert!(run.control(Continue));
        run.advance_at(due);
        run.advance_at(due);
        run.advance_at(due);
        assert_eq!(run.summary(), "1/1 succeeded");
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
