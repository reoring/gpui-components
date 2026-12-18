//! Session-only run history. It owns observations, not documents, editors or workers.

use gc_flow::{
    ExecutionRun, Flow, NodeId, NodePreview, NodeShape, NodeStatus, Revision, RunEvent, RunPhase,
    Subflow,
};
use gpui_kit::{ScrollStrategy, UniformListScrollHandle};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

const RUN_LIMIT: usize = 20;
const EVENT_LIMIT: usize = 512;
const NODE_LIMIT: usize = 256;
const BIN_LIMIT: usize = 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Page {
    #[default]
    Current,
    History,
    Run {
        number: u64,
        event: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Running,
    Paused,
    Completed,
    Stopped,
    Failed,
    Superseded,
}

pub(super) struct Snapshot {
    pub kind: String,
    pub preview: NodePreview,
}

/// Inclusive event indices. The representative transition also determines the color:
/// a success must not hide a failure, cancellation, debugger stop or retry in its bin.
#[derive(Clone, Copy)]
pub(super) struct StepBin {
    pub first: usize,
    pub last: usize,
    pub target: usize,
    steps: usize,
}

impl StepBin {
    fn priority(status: NodeStatus) -> u8 {
        match status {
            NodeStatus::Failed => 8,
            NodeStatus::Cancelled => 7,
            NodeStatus::Paused => 6,
            NodeStatus::Retrying => 5,
            NodeStatus::Running => 4,
            NodeStatus::Skipped => 3,
            NodeStatus::Succeeded => 2,
            NodeStatus::Queued => 1,
            NodeStatus::Idle => 0,
        }
    }

    fn merge(&mut self, next: Self, events: &[RunEvent]) {
        self.last = next.last;
        self.steps += next.steps;
        if Self::priority(events[next.target].status) > Self::priority(events[self.target].status) {
            self.target = next.target;
        }
    }

    fn append(bins: &mut Vec<Self>, events: &[RunEvent]) {
        let index = events.len() - 1;
        let new_step = index == 0 || events[index - 1].step != events[index].step;
        let next = Self {
            first: index,
            last: index,
            target: index,
            steps: usize::from(new_step),
        };
        // Double the number of whole steps per bin only when the rail fills.
        // A partial last bin keeps growing without rescanning the preceding events.
        let width = bins.first().map_or(1, |bin| bin.steps);
        if let Some(last) = bins.last_mut()
            && (!new_step || last.steps < width)
        {
            last.merge(next, events);
            return;
        }
        if bins.len() == BIN_LIMIT {
            for i in 0..BIN_LIMIT / 2 {
                let mut pair = bins[2 * i];
                pair.merge(bins[2 * i + 1], events);
                bins[i] = pair;
            }
            bins.truncate(BIN_LIMIT / 2);
        }
        bins.push(next);
    }
}

pub(super) struct Entry {
    pub number: u64,
    base: (Revision, u64),
    pub branch: String,
    pub group: Option<NodeId>,
    pub outcome: Outcome,
    started: Instant,
    pub elapsed: Duration,
    pub events: Vec<RunEvent>,
    pub bins: Vec<StepBin>,
    pub event_count: usize,
    pub nodes: HashMap<NodeId, Snapshot>,
    omitted_nodes: bool,
    failed: bool,
}

impl Entry {
    pub fn matches(&self, revision: Revision, draft: u64) -> bool {
        self.base == (revision, draft)
    }

    pub fn truncated(&self) -> bool {
        self.omitted_nodes || self.event_count > self.events.len()
    }

    fn observe<'a>(
        &mut self,
        phase: RunPhase,
        events: &[RunEvent],
        preview: impl Fn(NodeId) -> Option<&'a NodePreview>,
    ) {
        // The live log is append-only. Even after the archive fills, later transitions
        // can supply a measured value for a recorded node, or change the final outcome.
        let mut stopped = false;
        for event in &events[self.event_count..] {
            self.failed |= event.status == NodeStatus::Failed;
            stopped |= event.status == NodeStatus::Cancelled;
            if self.events.len() < EVENT_LIMIT {
                self.events.push(event.clone());
                StepBin::append(&mut self.bins, &self.events);
            }
            if let Some(node) = self.nodes.get_mut(&event.node)
                && let Some(sample) = preview(event.node)
                && node.preview != *sample
            {
                node.preview.clone_from(sample);
            }
        }
        self.event_count = events.len();
        self.outcome = match phase {
            RunPhase::Computing | RunPhase::Transferring => Outcome::Running,
            RunPhase::Paused => Outcome::Paused,
            RunPhase::Finished if stopped => Outcome::Stopped,
            RunPhase::Finished if self.failed => Outcome::Failed,
            RunPhase::Finished => Outcome::Completed,
        };
    }
}

#[derive(Default)]
pub(super) struct Timeline {
    runs: VecDeque<Entry>,
    page: Page,
    pub scroll: UniformListScrollHandle,
}

impl Timeline {
    pub fn begin<N, E>(
        &mut self,
        flow: &Flow<N, E>,
        draft: u64,
        branch: &str,
        scope: Option<&Subflow>,
    ) {
        self.sync(None);
        let number = self.latest_number() + 1;
        if self.runs.len() == RUN_LIMIT {
            let oldest = self.runs.pop_back().unwrap();
            if matches!(self.page, Page::Run { number, .. } if number == oldest.number) {
                self.page = Page::History;
            }
        }
        // Bind labels while the exact document is available. Apply the limit *after*
        // filtering so unrelated cards never crowd out a small group or its producers.
        let mut eligible = flow.nodes().iter().filter(|node| {
            node.shape != NodeShape::Group
                && scope.is_none_or(|scope| scope.required.contains(&node.id))
        });
        let nodes = eligible
            .by_ref()
            .take(NODE_LIMIT)
            .map(|node| {
                let snapshot = Snapshot {
                    kind: node.kind.clone(),
                    preview: NodePreview::default(),
                };
                (node.id, snapshot)
            })
            .collect();
        self.runs.push_front(Entry {
            number,
            base: (flow.revision(), draft),
            branch: branch.to_owned(),
            group: scope.map(|scope| scope.group),
            outcome: Outcome::Running,
            started: Instant::now(),
            elapsed: Duration::ZERO,
            events: Vec::new(),
            bins: Vec::new(),
            event_count: 0,
            nodes,
            omitted_nodes: eligible.next().is_some(),
            failed: false,
        });
    }

    pub fn sync(&mut self, run: Option<&dyn ExecutionRun>) {
        let Some(entry) = self.runs.front_mut() else {
            return;
        };
        if !matches!(entry.outcome, Outcome::Running | Outcome::Paused) {
            return;
        }
        // Elapsed wall time includes presentation intervals and pauses. A sealed
        // entry never samples the clock again, even when the live log remains open.
        entry.elapsed = entry.started.elapsed();
        if let Some(run) = run {
            entry.observe(run.phase(), run.events(), |id| run.preview(id));
        } else {
            entry.outcome = Outcome::Superseded;
        }
    }

    pub fn latest_number(&self) -> u64 {
        self.runs.front().map_or(0, |entry| entry.number)
    }

    pub fn runs(&self) -> &VecDeque<Entry> {
        &self.runs
    }

    pub fn get(&self, number: u64) -> Option<&Entry> {
        self.runs.iter().find(|entry| entry.number == number)
    }

    pub fn page(&self) -> Page {
        self.page
    }

    pub fn select(&mut self, page: Page) {
        // A click on an evicted run must not select its successor in the same slot.
        if let Page::Run { number, event } = page {
            if self.get(number).is_none() {
                return;
            }
            self.scroll.scroll_to_item(event, ScrollStrategy::Center);
        }
        self.page = page;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_flow::{Node, Sample, Vec2};

    fn card(id: u64, kind: &str) -> Node<()> {
        Node {
            id: NodeId(id),
            kind: kind.into(),
            shape: NodeShape::Card,
            collapsed: false,
            parent: None,
            position: Vec2::ZERO,
            size: Vec2::new(240., 180.),
            min_size: Vec2::new(1., 1.),
            handles: vec![],
            data: (),
        }
    }

    fn event(step: usize, status: NodeStatus) -> RunEvent {
        RunEvent {
            step,
            node: NodeId(1),
            status,
            detail: format!("step {step}"),
        }
    }

    #[test]
    fn rail_keeps_whole_steps_and_points_to_the_most_important_transition() {
        let mut events = vec![
            event(0, NodeStatus::Succeeded),
            event(0, NodeStatus::Failed),
            event(1, NodeStatus::Running),
            event(1, NodeStatus::Paused),
        ];
        let mut bins = Vec::new();
        for len in 1..=events.len() {
            StepBin::append(&mut bins, &events[..len]);
        }
        assert_eq!(bins.len(), 2);
        assert_eq!((bins[0].target, bins[1].target), (1, 3));

        for step in 2..=3 * BIN_LIMIT {
            for status in [NodeStatus::Succeeded, NodeStatus::Running] {
                events.push(event(step, status));
                StepBin::append(&mut bins, &events);
            }
        }
        assert!(bins.len() <= BIN_LIMIT);
        assert_eq!(bins[0].target, 1);
        let mut next = 0;
        for bin in bins {
            assert_eq!(bin.first, next);
            assert!((bin.first..=bin.last).contains(&bin.target));
            if next > 0 {
                assert_ne!(events[next - 1].step, events[next].step);
            }
            next = bin.last + 1;
        }
        assert_eq!(next, events.len());
    }

    #[test]
    fn eviction_does_not_retarget_a_selection_or_a_pending_click() {
        let flow = Flow::<(), ()>::try_new(vec![card(1, "Log")], vec![]).unwrap();
        let mut timeline = Timeline::default();
        timeline.begin(&flow, 0, "first", None);
        let first = Page::Run {
            number: 1,
            event: 0,
        };
        timeline.select(first);
        for _ in 1..RUN_LIMIT {
            timeline.begin(&flow, 0, "next", None);
        }
        assert_eq!(timeline.page(), first);
        assert_eq!(timeline.get(1).unwrap().outcome, Outcome::Superseded);
        timeline.begin(&flow, 0, "last", None);
        timeline.select(first);
        assert_eq!(timeline.page(), Page::History);
        assert!(timeline.get(1).is_none());
        assert_eq!(timeline.runs().back().unwrap().number, 2);
        assert_eq!(timeline.runs().front().unwrap().branch, "last");
        timeline.sync(None);
        assert_eq!(timeline.runs()[0].outcome, Outcome::Superseded);
    }

    #[test]
    fn replacement_with_the_same_id_keeps_the_original_labels_steps_and_values() {
        let original = Flow::<(), ()>::try_new(vec![card(1, "Length")], vec![]).unwrap();
        let mut timeline = Timeline::default();
        timeline.begin(&original, 4, "release", None);
        let mut events = vec![event(1, NodeStatus::Paused)];
        let mut sample = NodePreview {
            inputs: vec![(
                0,
                Sample::Text {
                    text: "東京".into(),
                    chars: 2,
                },
            )],
            outputs: vec![],
        };
        let entry = &mut timeline.runs[0];
        entry.observe(RunPhase::Paused, &events, |_| Some(&sample));
        entry.observe(RunPhase::Paused, &events, |_| panic!("unchanged frame"));
        sample.outputs.push((0, Sample::Number(2.)));
        events.push(event(2, NodeStatus::Succeeded));
        entry.observe(RunPhase::Finished, &events, |_| Some(&sample));
        sample.outputs.clear();
        events[0].detail.clear();
        let replacement = Flow::<(), ()>::try_new(vec![card(1, "Log")], vec![]).unwrap();
        timeline.sync(None);
        timeline.begin(&replacement, 4, "other", None);
        let saved = timeline.get(1).unwrap();
        assert!(saved.matches(original.revision(), 4));
        assert!(!saved.matches(original.revision(), 5));
        assert!(!saved.matches(replacement.revision(), 4));
        assert_eq!(saved.branch, "release");
        assert_eq!(saved.outcome, Outcome::Completed);
        assert_eq!(
            saved.events,
            [
                event(1, NodeStatus::Paused),
                event(2, NodeStatus::Succeeded)
            ]
        );
        let node = &saved.nodes[&NodeId(1)];
        assert_eq!(node.kind, "Length");
        assert_eq!(node.preview.inputs, sample.inputs);
        assert_eq!(node.preview.outputs, [(0, Sample::Number(2.))]);
    }

    #[test]
    fn truncation_preserves_late_outcomes_and_limits_only_nodes_in_scope() {
        let mut nodes: Vec<_> = (1..=NODE_LIMIT as u64 + 1)
            .map(|id| card(id, "Log"))
            .collect();
        let mut group = card(500, "Group");
        group.shape = NodeShape::Group;
        nodes.last_mut().unwrap().parent = Some(group.id);
        nodes.push(group);
        let flow = Flow::<(), ()>::try_new(nodes, vec![]).unwrap();
        let mut timeline = Timeline::default();
        timeline.begin(&flow, 0, "main", None);
        let entry = &mut timeline.runs[0];
        assert!(entry.truncated());
        assert_eq!(entry.nodes.len(), NODE_LIMIT);
        let mut events: Vec<_> = (0..EVENT_LIMIT)
            .map(|i| event(i, NodeStatus::Retrying))
            .collect();
        events.push(event(EVENT_LIMIT, NodeStatus::Failed));
        entry.observe(RunPhase::Computing, &events, |_| None);
        events.push(event(EVENT_LIMIT + 1, NodeStatus::Succeeded));
        entry.observe(RunPhase::Finished, &events, |_| None);
        assert_eq!(entry.outcome, Outcome::Failed);
        assert_eq!(entry.events, events[..EVENT_LIMIT]);
        assert_eq!(entry.event_count, EVENT_LIMIT + 2);
        let scope = flow.subflow(NodeId(500)).unwrap();
        timeline.begin(&flow, 0, "main", Some(&scope));
        let scoped = &mut timeline.runs[0];
        assert_eq!(scoped.group, Some(NodeId(500)));
        assert!(scoped.nodes.contains_key(&NodeId(NODE_LIMIT as u64 + 1)));
        assert!(!scoped.truncated());
        events[EVENT_LIMIT].status = NodeStatus::Cancelled;
        scoped.observe(RunPhase::Finished, &events[..=EVENT_LIMIT], |_| None);
        assert!(scoped.truncated());
        assert_eq!(scoped.outcome, Outcome::Stopped);
    }
}
