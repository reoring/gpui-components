use std::{
    collections::{HashMap, HashSet, VecDeque},
    hash::Hash,
    mem,
};

use crate::{
    Attachment, Change, Connection, Edge, EdgeId, Edit, EditRequest, Flow, FlowError, Node, NodeId,
    Revision, Vec2,
};

/// A bounded journal for one host's document. Editing the flow outside this journal
/// invalidates both stacks. A limit of zero commits edits without retaining them.
pub struct History<N, E> {
    limit: usize,
    expected: Option<Revision>,
    undo: VecDeque<Delta<N, E>>,
    redo: Vec<Delta<N, E>>,
}

impl<N: Clone, E: Clone> History<N, E> {
    pub fn new(limit: usize) -> Self {
        Self {
            limit,
            expected: None,
            undo: VecDeque::new(),
            redo: Vec::new(),
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn sync(&mut self, flow: &Flow<N, E>) {
        if self.expected != Some(flow.revision()) {
            self.undo.clear();
            self.redo.clear();
            self.expected = Some(flow.revision());
        }
    }

    fn record(&mut self, flow: &Flow<N, E>, delta: Delta<N, E>) {
        self.redo.clear();
        if self.undo.len() == self.limit {
            self.undo.pop_front();
        }
        self.undo.push_back(delta);
        self.expected = Some(flow.revision());
    }

    pub fn apply(
        &mut self,
        flow: &mut Flow<N, E>,
        request: EditRequest,
        new_edge: Option<(EdgeId, E)>,
    ) -> Result<(), FlowError> {
        self.sync(flow);
        if self.limit == 0 || request.base != flow.revision() {
            return flow.apply(request, new_edge);
        }
        let inverse = Delta::capture(flow, &request.edit);
        flow.apply(request, new_edge)?;
        self.record(flow, inverse.expect("accepted edit has an inverse"));
        Ok(())
    }

    /// Record the node and its optional new or redirected wire as one step.
    pub fn insert(
        &mut self,
        flow: &mut Flow<N, E>,
        base: Revision,
        node: Node<N>,
        attachment: Option<Attachment<E>>,
    ) -> Result<(), FlowError> {
        self.sync(flow);
        if self.limit == 0 || base != flow.revision() {
            return flow.insert(base, node, attachment);
        }
        let node_index = flow.nodes().len();
        let edge_index = flow.edges().len();
        let reconnect = match &attachment {
            Some(Attachment::Reconnect { edge, .. }) => previous_wire(flow, *edge),
            _ => None,
        };
        flow.insert(base, node, attachment)?;
        let mut edges = Rows::new(Vec::new());
        if flow.edges().len() > edge_index {
            edges.slots.push((edge_index, None));
        }
        if let Some((i, connection)) = reconnect {
            edges.updates.push((i, i, connection));
        }
        self.record(
            flow,
            Delta::Structure {
                nodes: Rows::new(vec![(node_index, None)]),
                edges,
            },
        );
        Ok(())
    }

    /// Validate the complete resulting graph before committing a single undo step.
    pub fn change(&mut self, flow: &mut Flow<N, E>, change: Change<N, E>) -> Result<(), FlowError> {
        if change.base != flow.revision() {
            return Err(FlowError::StaleRevision);
        }
        if change.add.nodes.is_empty()
            && change.add.edges.is_empty()
            && change.remove_nodes.is_empty()
            && change.remove_edges.is_empty()
            && change.reparent.is_empty()
            && change.reconnect.is_empty()
        {
            return Err(FlowError::InvalidStructure);
        }
        // A removed ID cannot be reused by an addition in the same request.
        if change.add.nodes.iter().any(|n| flow.node(n.id).is_some())
            || change.add.edges.iter().any(|e| flow.edge(e.id).is_some())
        {
            return Err(FlowError::InvalidStructure);
        }

        let remember = self.limit != 0;
        let (nodes, mut node_delta) = Rows::stage(
            flow.nodes(),
            change.add.nodes,
            change.remove_nodes,
            change
                .reparent
                .into_iter()
                .map(|(id, p, pos)| (id, (p, pos))),
            |n| n.id,
            swap_frame,
            remember,
        )?;
        let (edges, mut edge_delta) = Rows::stage(
            flow.edges(),
            change.add.edges,
            change.remove_edges,
            change.reconnect.into_iter(),
            |e| e.id,
            swap_wire,
            remember,
        )?;
        let next = Flow::try_new(nodes, edges)?;
        self.sync(flow);
        let previous = mem::replace(flow, next);
        if remember {
            let (nodes, edges) = previous.into_parts();
            node_delta.take_removed(nodes);
            edge_delta.take_removed(edges);
            self.record(
                flow,
                Delta::Structure {
                    nodes: node_delta,
                    edges: edge_delta,
                },
            );
        }
        Ok(())
    }

    pub fn undo(&mut self, flow: &mut Flow<N, E>) -> bool {
        self.sync(flow);
        let Some(delta) = self.undo.pop_back() else {
            return false;
        };
        self.redo.push(delta.replay(flow));
        self.expected = Some(flow.revision());
        true
    }

    pub fn redo(&mut self, flow: &mut Flow<N, E>) -> bool {
        self.sync(flow);
        let Some(delta) = self.redo.pop() else {
            return false;
        };
        self.undo.push_back(delta.replay(flow));
        self.expected = Some(flow.revision());
        true
    }
}

type Frame = (Option<NodeId>, Vec2);

fn swap_frame<N>(node: &mut Node<N>, frame: &mut Frame) {
    mem::swap(&mut node.parent, &mut frame.0);
    mem::swap(&mut node.position, &mut frame.1);
}

fn swap_wire<E>(edge: &mut Edge<E>, wire: &mut Connection) {
    mem::swap(&mut edge.connection, wire);
}

enum Delta<N, E> {
    Edit(Edit),
    Structure {
        nodes: Rows<Node<N>, Frame>,
        edges: Rows<Edge<E>, Connection>,
    },
}

struct Rows<T, U> {
    // Paint indices in the original list followed by all additions. Each slot
    // owns its payload only while that row is absent from the document.
    slots: Vec<(usize, Option<T>)>,
    // Current index, opposite index, and just the fields changed on a survivor.
    updates: Vec<(usize, usize, U)>,
}

impl<T: Clone, U> Rows<T, U> {
    fn new(slots: Vec<(usize, Option<T>)>) -> Self {
        Self {
            slots,
            updates: Vec::new(),
        }
    }

    fn stage<K: Eq + Hash>(
        original: &[T],
        add: Vec<T>,
        remove: Vec<K>,
        updates: impl ExactSizeIterator<Item = (K, U)>,
        id: impl Fn(&T) -> K,
        swap: fn(&mut T, &mut U),
        remember: bool,
    ) -> Result<(Vec<T>, Self), FlowError> {
        let kept = original
            .len()
            .checked_sub(remove.len())
            .ok_or(FlowError::InvalidStructure)?;
        let mut pending = HashMap::with_capacity(remove.len() + updates.len());
        for (key, op) in remove
            .into_iter()
            .map(|key| (key, None))
            .chain(updates.map(|(key, value)| (key, Some(value))))
        {
            if pending.insert(key, op).is_some() {
                return Err(FlowError::InvalidStructure);
            }
        }

        let mut next = Vec::with_capacity(kept + add.len());
        let mut delta = Self::new(Vec::new());
        for (i, item) in original.iter().enumerate() {
            let update = match pending.remove(&id(item)) {
                Some(None) => {
                    if remember {
                        delta.slots.push((i, None));
                    }
                    continue;
                }
                Some(value) => value,
                None => None,
            };
            let mut row = item.clone();
            if let Some(mut value) = update {
                swap(&mut row, &mut value);
                if remember {
                    delta.updates.push((next.len(), i, value));
                }
            }
            next.push(row);
        }
        if !pending.is_empty() {
            return Err(FlowError::InvalidStructure);
        }
        if remember {
            delta
                .slots
                .extend((0..add.len()).map(|i| (original.len() + i, None)));
        }
        next.extend(add);
        Ok((next, delta))
    }

    // Once validation succeeds, move removed payloads out of the old graph.
    fn take_removed(&mut self, mut original: Vec<T>) {
        for (index, slot) in self.slots.iter_mut().rev() {
            if *index < original.len() {
                *slot = Some(original.swap_remove(*index));
            }
        }
    }

    fn replay(&mut self, rows: &mut Vec<T>, swap: fn(&mut T, &mut U)) {
        for (current, other, value) in &mut self.updates {
            swap(&mut rows[*current], value);
            mem::swap(current, other);
        }
        swap_slots(rows, &mut self.slots);
    }
}

fn previous_wire<N, E>(flow: &Flow<N, E>, id: EdgeId) -> Option<(usize, Connection)> {
    flow.edges()
        .iter()
        .enumerate()
        .find(|(_, edge)| edge.id == id)
        .map(|(index, edge)| (index, edge.connection))
}

impl<N: Clone, E: Clone> Delta<N, E> {
    fn capture(flow: &Flow<N, E>, edit: &Edit) -> Option<Self> {
        Some(match edit {
            Edit::Move(moves) => {
                let ids: HashSet<_> = moves.iter().map(|&(id, _)| id).collect();
                Self::Edit(Edit::Move(
                    flow.nodes()
                        .iter()
                        .filter(|node| ids.contains(&node.id))
                        .map(|node| (node.id, node.position))
                        .collect(),
                ))
            }
            Edit::Collapse { node, .. } => Self::Edit(Edit::Collapse {
                node: *node,
                collapsed: flow.node(*node)?.collapsed,
            }),
            Edit::Resize { node, .. } => Self::Edit(Edit::Resize {
                node: *node,
                size: flow.nodes().iter().find(|n| n.id == *node)?.size,
            }),
            Edit::Reconnect { edge, .. } => Self::Edit(Edit::Reconnect {
                edge: *edge,
                connection: previous_wire(flow, *edge)?.1,
            }),
            Edit::Connect(_) => Self::Structure {
                nodes: Rows::new(Vec::new()),
                edges: Rows::new(vec![(flow.edges().len(), None)]),
            },
            Edit::Disconnect(id) => {
                let index = flow.edges().iter().position(|edge| edge.id == *id)?;
                Self::Structure {
                    nodes: Rows::new(Vec::new()),
                    edges: Rows::new(vec![(index, Some(flow.edges()[index].clone()))]),
                }
            }
            Edit::Delete(ids) => Self::deletion(flow, ids),
            Edit::InsertAt { .. } | Edit::Convert { .. } => return None,
        })
    }

    fn deletion(flow: &Flow<N, E>, ids: &[NodeId]) -> Self {
        // Paint order need not be parent-first. Walk only the requested subtrees.
        let mut children: HashMap<NodeId, Vec<NodeId>> = HashMap::new();
        for node in flow.nodes() {
            if let Some(parent) = node.parent {
                children.entry(parent).or_default().push(node.id);
            }
        }
        let mut pending = ids.to_vec();
        let mut removed = HashSet::new();
        while let Some(id) = pending.pop() {
            if removed.insert(id)
                && let Some(descendants) = children.get(&id)
            {
                pending.extend(descendants);
            }
        }
        Self::Structure {
            nodes: Rows::new(
                flow.nodes()
                    .iter()
                    .enumerate()
                    .filter(|(_, node)| removed.contains(&node.id))
                    .map(|(i, node)| (i, Some(node.clone())))
                    .collect(),
            ),
            edges: Rows::new(
                flow.edges()
                    .iter()
                    .enumerate()
                    .filter(|(_, edge)| {
                        let Connection { source, target } = edge.connection;
                        removed.contains(&source.node) || removed.contains(&target.node)
                    })
                    .map(|(i, edge)| (i, Some(edge.clone())))
                    .collect(),
            ),
        }
    }

    // Only reached at the exact expected revision. Both states have already
    // passed core validation; replay never reuses either state's revision.
    fn replay(self, flow: &mut Flow<N, E>) -> Self {
        match self {
            Self::Edit(edit) => {
                let inverse = Self::capture(flow, &edit).expect("recorded edit has an inverse");
                let request = EditRequest {
                    base: flow.revision(),
                    edit,
                };
                flow.apply(request, None).expect("valid recorded edit");
                inverse
            }
            Self::Structure {
                mut nodes,
                mut edges,
            } => {
                let empty = Flow::try_new(Vec::new(), Vec::new()).unwrap();
                let (mut ns, mut es) = mem::replace(flow, empty).into_parts();
                nodes.replay(&mut ns, swap_frame);
                edges.replay(&mut es, swap_wire);
                *flow = Flow::try_new(ns, es).expect("valid recorded structure");
                Self::Structure { nodes, edges }
            }
        }
    }
}

fn swap_slots<T>(items: &mut Vec<T>, slots: &mut [(usize, Option<T>)]) {
    match slots {
        [] => return,
        [(index, value)] => {
            if let Some(item) = value.take() {
                items.insert(*index, item);
            } else {
                *value = Some(items.remove(*index));
            }
            return;
        }
        _ => {}
    }
    // Merge the unchanged runs once, rather than shifting the tail per descendant.
    let len = slots.iter().fold(
        items.len(),
        |len, (_, slot)| {
            if slot.is_some() { len + 1 } else { len - 1 }
        },
    );
    let mut merged = Vec::with_capacity(len);
    let mut old = items.drain(..);
    let mut start = 0;
    for (index, value) in slots {
        merged.extend(old.by_ref().take(*index - start));
        if let Some(item) = value.take() {
            merged.push(item);
        } else {
            *value = old.next();
        }
        start = *index + 1;
    }
    merged.extend(old);
    *items = merged;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Endpoint, Handle, NodeShape, Role, Socket};

    fn node(id: u64) -> Node<u64> {
        Node {
            shape: crate::NodeShape::Card,
            collapsed: false,
            id: NodeId(id),
            kind: "test".into(),
            parent: None,
            position: Vec2::new(id as f32, 0.),
            size: Vec2::new(80., 60.),
            min_size: Vec2::new(40., 30.),
            handles: [Role::Source, Role::Target]
                .into_iter()
                .map(|role| Handle {
                    role,
                    key: 1,
                    offset: 0.5,
                    socket: Socket(1),
                    single: role == Role::Target,
                })
                .collect(),
            data: id + 100,
        }
    }

    fn wire(from: u64, to: u64) -> Connection {
        Connection {
            source: Endpoint {
                node: NodeId(from),
                role: Role::Source,
                key: 1,
            },
            target: Endpoint {
                node: NodeId(to),
                role: Role::Target,
                key: 1,
            },
        }
    }

    fn edge(id: u64, from: u64, to: u64) -> Edge<u64> {
        Edge {
            id: EdgeId(id),
            connection: wire(from, to),
            data: id + 200,
        }
    }

    fn graph() -> Flow<u64, u64> {
        Flow::try_new(vec![node(1), node(2), node(3)], vec![edge(7, 1, 2)]).unwrap()
    }

    fn apply(history: &mut History<u64, u64>, flow: &mut Flow<u64, u64>, edit: Edit) {
        let request = EditRequest {
            base: flow.revision(),
            edit,
        };
        history.apply(flow, request, None).unwrap();
    }

    fn wires(flow: &Flow<u64, u64>) -> Vec<(EdgeId, Connection, u64)> {
        flow.edges()
            .iter()
            .map(|e| (e.id, e.connection, e.data))
            .collect()
    }

    fn frames(flow: &Flow<u64, u64>) -> Vec<(NodeId, Option<NodeId>, Vec2)> {
        flow.nodes()
            .iter()
            .map(|n| (n.id, n.parent, n.position))
            .collect()
    }

    #[test]
    fn group_and_ungroup_each_restore_local_frames_in_one_step() {
        let mut flow = graph();
        let mut history = History::new(2);
        let initial = frames(&flow);
        let before = flow.revision();
        let mut group = node(4);
        group.shape = NodeShape::Group;
        group.kind = "Group".into();
        group.handles.clear();
        group.position = Vec2::new(-10., -50.);
        let mut change = Change::new(before);
        change.add.nodes.push(group);
        change.reparent = vec![
            (NodeId(3), Some(NodeId(4)), Vec2::new(13., 50.)),
            (NodeId(1), Some(NodeId(4)), Vec2::new(11., 50.)),
        ];
        history.change(&mut flow, change).unwrap();
        let grouped = frames(&flow);
        let grouped_revision = flow.revision();
        assert_eq!(
            grouped[0],
            (NodeId(1), Some(NodeId(4)), Vec2::new(11., 50.))
        );
        assert_eq!(
            grouped[2],
            (NodeId(3), Some(NodeId(4)), Vec2::new(13., 50.))
        );

        let mut change = Change::new(grouped_revision);
        change.remove_nodes.push(NodeId(4));
        change.reparent = vec![initial[0], initial[2]];
        history.change(&mut flow, change).unwrap();
        assert_eq!(frames(&flow), initial);
        assert!(history.undo(&mut flow));
        assert_ne!(flow.revision(), grouped_revision);
        assert_eq!(frames(&flow), grouped);
        assert!(history.undo(&mut flow));
        assert_ne!(flow.revision(), before);
        assert_eq!(frames(&flow), initial);
        assert!(!history.can_undo());
        assert!(history.redo(&mut flow));
        assert_ne!(flow.revision(), grouped_revision);
        assert_eq!(frames(&flow), grouped);
        assert!(history.redo(&mut flow));
        assert_eq!(frames(&flow), initial);
        assert_eq!(wires(&flow), [(EdgeId(7), wire(1, 2), 207)]);
    }

    #[test]
    fn splitting_a_wire_keeps_its_identity_and_payload_downstream() {
        let mut flow = graph();
        let mut history = History::new(2);
        let mut relay = node(4);
        relay.shape = NodeShape::Reroute;
        relay.kind = "Reroute".into();
        relay.size = Vec2::new(44., 24.);
        relay.min_size = relay.size;
        for handle in &mut relay.handles {
            handle.key = 0;
        }
        let mut upstream = edge(8, 1, 4);
        upstream.connection.target.key = 0;
        let mut downstream = wire(4, 2);
        downstream.source.key = 0;
        let split = [
            (EdgeId(7), downstream, 207),
            (EdgeId(8), upstream.connection, 208),
        ];
        let mut change = Change::new(flow.revision());
        change.add.nodes.push(relay);
        change.add.edges.push(upstream);
        change.reconnect.push((EdgeId(7), downstream));
        history.change(&mut flow, change).unwrap();
        assert_eq!(wires(&flow), split);
        assert!(history.undo(&mut flow));
        assert!(flow.node(NodeId(4)).is_none());
        assert_eq!(wires(&flow), [(EdgeId(7), wire(1, 2), 207)]);
        assert!(!history.can_undo());
        assert!(history.redo(&mut flow));
        assert_eq!(flow.nodes()[3].shape, NodeShape::Reroute);
        assert_eq!(wires(&flow), split);
    }

    #[test]
    fn paste_appends_in_fragment_order_with_children_before_parents() {
        let mut flow = graph();
        let mut history = History::new(2);
        let initial = frames(&flow);
        let mut child = node(9);
        child.parent = Some(NodeId(8));
        let mut change = Change::new(flow.revision());
        change.add.nodes = vec![child, node(8), node(6)];
        change.add.edges = vec![edge(11, 8, 9), edge(10, 9, 6)];
        history.change(&mut flow, change).unwrap();
        let pasted = frames(&flow);
        assert_eq!(&pasted[..3], &initial);
        assert_eq!(pasted[3], (NodeId(9), Some(NodeId(8)), Vec2::new(9., 0.)));
        assert_eq!((pasted[4].0, pasted[5].0), (NodeId(8), NodeId(6)));
        let connected = [
            (EdgeId(7), wire(1, 2), 207),
            (EdgeId(11), wire(8, 9), 211),
            (EdgeId(10), wire(9, 6), 210),
        ];
        assert_eq!(wires(&flow), connected);
        assert!(history.undo(&mut flow));
        assert_eq!(frames(&flow), initial);
        assert_eq!(wires(&flow), [(EdgeId(7), wire(1, 2), 207)]);
        assert!(!history.can_undo());
        assert!(history.redo(&mut flow));
        assert_eq!(frames(&flow), pasted);
        assert_eq!(wires(&flow), connected);
    }

    #[test]
    fn simultaneous_removals_and_additions_shift_surviving_frames_and_wires() {
        let mut flow = Flow::try_new(
            (1..=5).map(node).collect(),
            vec![edge(7, 1, 2), edge(8, 1, 3), edge(9, 3, 4), edge(10, 2, 5)],
        )
        .unwrap();
        let mut history = History::new(1);
        let original = (frames(&flow), wires(&flow));
        let mut change = Change::new(flow.revision());
        change.remove_nodes = vec![NodeId(4), NodeId(2)];
        change.remove_edges = vec![EdgeId(9), EdgeId(7)];
        change.add.nodes = vec![node(7), node(6)];
        change.add.edges.push(edge(12, 6, 7));
        change
            .reparent
            .push((NodeId(5), Some(NodeId(7)), Vec2::ZERO));
        change.reconnect.push((EdgeId(10), wire(3, 5)));
        history.change(&mut flow, change).unwrap();
        for _ in 0..2 {
            assert_eq!(
                flow.nodes().iter().map(|n| n.data).collect::<Vec<_>>(),
                [101, 103, 105, 107, 106]
            );
            assert_eq!(frames(&flow)[2], (NodeId(5), Some(NodeId(7)), Vec2::ZERO));
            assert_eq!(
                wires(&flow),
                [
                    (EdgeId(8), wire(1, 3), 208),
                    (EdgeId(10), wire(3, 5), 210),
                    (EdgeId(12), wire(6, 7), 212),
                ]
            );
            assert!(history.undo(&mut flow));
            assert_eq!((frames(&flow), wires(&flow)), original);
            assert!(history.redo(&mut flow));
        }
    }

    #[test]
    fn rejected_changes_leave_both_stacks_and_the_revision_intact() {
        let mut flow = graph();
        let mut history = History::new(3);
        let stale = flow.revision();
        for id in [4, 5] {
            let mut change = Change::new(flow.revision());
            change.add.nodes.push(node(id));
            history.change(&mut flow, change).unwrap();
        }
        assert!(history.undo(&mut flow));
        let base = flow.revision();
        let original = (frames(&flow), wires(&flow));
        let mut outdated = Change::new(stale);
        outdated.add.nodes.push(node(6));
        assert_eq!(
            history.change(&mut flow, outdated),
            Err(FlowError::StaleRevision)
        );
        let invalid: &[fn(&mut Change<u64, u64>)] = &[
            |_| {},
            |c| c.add.nodes = vec![node(6), node(6)],
            |c| c.remove_nodes = vec![NodeId(3); 2],
            |c| c.remove_edges = vec![EdgeId(7); 2],
            |c| c.reparent = vec![(NodeId(3), None, Vec2::ZERO); 2],
            |c| c.reconnect = vec![(EdgeId(7), wire(3, 2)); 2],
            |c| c.remove_nodes.push(NodeId(99)),
            |c| c.remove_edges.push(EdgeId(99)),
            |c| c.reparent.push((NodeId(99), None, Vec2::ZERO)),
            |c| c.reconnect.push((EdgeId(99), wire(3, 2))),
            |c| {
                c.remove_nodes.push(NodeId(3));
                c.reparent.push((NodeId(3), None, Vec2::ZERO));
            },
            |c| {
                c.remove_edges.push(EdgeId(7));
                c.reconnect.push((EdgeId(7), wire(3, 2)));
            },
            |c| {
                c.remove_nodes.push(NodeId(3));
                c.add.nodes.push(node(3));
            },
            |c| {
                c.remove_edges.push(EdgeId(7));
                c.add.edges.push(edge(7, 3, 2));
            },
            |c| c.remove_nodes.push(NodeId(1)),
            |c| c.reparent.push((NodeId(1), Some(NodeId(99)), Vec2::ZERO)),
            |c| c.reparent.push((NodeId(3), None, Vec2::new(f32::NAN, 0.))),
            |c| {
                c.reparent.push((NodeId(1), Some(NodeId(2)), Vec2::ZERO));
                c.reparent.push((NodeId(2), Some(NodeId(1)), Vec2::ZERO));
            },
            |c| {
                let mut bad = node(6);
                bad.handles[1].socket = Socket(2);
                c.add.nodes.push(bad);
                c.add.edges.push(edge(9, 1, 6));
            },
        ];
        for (case, prepare) in invalid.iter().enumerate() {
            let mut change = Change::new(base);
            prepare(&mut change);
            assert!(history.change(&mut flow, change).is_err(), "case {case}");
            assert_eq!(flow.revision(), base);
            assert_eq!((frames(&flow), wires(&flow)), original);
        }
        assert!(history.redo(&mut flow));
        assert_eq!(flow.nodes()[4].data, 105);
        assert!(history.undo(&mut flow));
        assert!(history.undo(&mut flow));
        assert!(flow.node(NodeId(4)).is_none());
        let mut branch = Change::new(flow.revision());
        branch.add.nodes.push(node(6));
        history.change(&mut flow, branch).unwrap();
        assert!(!history.can_redo());
    }

    #[test]
    fn folding_preserves_the_resized_frame_and_wire_across_replay() {
        let mut flow = graph();
        let mut history = History::new(3);
        let id = NodeId(1);
        let size = Vec2::new(202., 155.);
        apply(&mut history, &mut flow, Edit::Resize { node: id, size });
        apply(
            &mut history,
            &mut flow,
            Edit::Collapse {
                node: id,
                collapsed: true,
            },
        );
        assert!(flow.node(id).unwrap().collapsed);
        assert!(history.undo(&mut flow));
        assert!(!flow.node(id).unwrap().collapsed);
        assert_eq!(flow.node(id).unwrap().size, size);
        assert!(history.redo(&mut flow));
        assert!(flow.node(id).unwrap().collapsed);
        assert_eq!(flow.node(id).unwrap().size, size);
        assert_eq!(wires(&flow), [(EdgeId(7), wire(1, 2), 207)]);
    }

    #[test]
    fn move_and_resize_replay_local_frames_with_fresh_revisions() {
        let mut child = node(1);
        child.parent = Some(NodeId(2));
        let mut flow = Flow::try_new(vec![child, node(2), node(3)], vec![]).unwrap();
        let mut history = History::new(2);
        let before = flow.revision();
        let pos = Vec2::new(-12., 30.);
        let size = Vec2::new(140., 70.);
        apply(
            &mut history,
            &mut flow,
            Edit::Move(vec![(NodeId(3), Vec2::ZERO), (NodeId(1), pos)]),
        );
        let moved = flow.revision();
        apply(
            &mut history,
            &mut flow,
            Edit::Resize {
                node: NodeId(1),
                size,
            },
        );
        let resized = flow.revision();
        assert!(history.undo(&mut flow));
        assert_eq!(flow.nodes()[0].size, Vec2::new(80., 60.));
        assert_eq!(flow.nodes()[0].position, pos);
        assert_ne!(flow.revision(), moved);
        assert!(history.undo(&mut flow));
        assert_ne!(flow.revision(), before);
        assert_eq!(flow.nodes()[0].position, Vec2::new(1., 0.));
        assert_eq!(flow.nodes()[2].position, Vec2::new(3., 0.));
        assert!(history.redo(&mut flow));
        assert!(history.redo(&mut flow));
        assert_ne!(flow.revision(), resized);
        assert_eq!(flow.nodes()[0].position, pos);
        assert_eq!(flow.nodes()[2].position, Vec2::ZERO);
        assert_eq!(flow.nodes()[0].size, size);
    }

    #[test]
    fn reconnect_preserves_identity_and_disconnect_restores_order() {
        let mut flow = graph();
        let mut history = History::new(3);
        let request = EditRequest {
            base: flow.revision(),
            edit: Edit::Connect(wire(1, 3)),
        };
        history
            .apply(&mut flow, request, Some((EdgeId(9), 55)))
            .unwrap();
        let original = wires(&flow);
        apply(
            &mut history,
            &mut flow,
            Edit::Reconnect {
                edge: EdgeId(7),
                connection: wire(3, 2),
            },
        );
        apply(&mut history, &mut flow, Edit::Disconnect(EdgeId(7)));
        assert_eq!(wires(&flow), [(EdgeId(9), wire(1, 3), 55)]);
        assert!(history.undo(&mut flow));
        assert_eq!(wires(&flow)[0], (EdgeId(7), wire(3, 2), 207));
        assert!(history.undo(&mut flow));
        assert_eq!(wires(&flow), original);
        assert!(history.undo(&mut flow));
        assert_eq!(wires(&flow), [(EdgeId(7), wire(1, 2), 207)]);
        assert!(history.redo(&mut flow));
        assert_eq!(wires(&flow), original);
        assert!(history.redo(&mut flow));
        assert_eq!(wires(&flow)[0], (EdgeId(7), wire(3, 2), 207));
        assert!(history.redo(&mut flow));
        assert_eq!(wires(&flow), [(EdgeId(9), wire(1, 3), 55)]);
    }

    #[test]
    fn insertion_and_either_kind_of_attachment_are_one_step() {
        for attachment in [
            Attachment::New(edge(8, 1, 4)),
            Attachment::Reconnect {
                edge: EdgeId(7),
                connection: wire(1, 4),
            },
        ] {
            let mut flow = graph();
            let mut history = History::new(4);
            let before = flow.revision();
            history
                .insert(&mut flow, before, node(4), Some(attachment))
                .unwrap();
            let inserted = flow.revision();
            let connected = wires(&flow);
            assert_eq!(connected.last().unwrap().1, wire(1, 4));
            assert!(history.undo(&mut flow));
            assert_ne!(flow.revision(), before);
            assert_eq!(flow.nodes().len(), 3);
            assert_eq!(wires(&flow), [(EdgeId(7), wire(1, 2), 207)]);
            assert!(!history.can_undo());
            assert!(history.redo(&mut flow));
            assert_ne!(flow.revision(), inserted);
            assert_eq!(flow.nodes()[3].data, 104);
            assert_eq!(wires(&flow), connected);
            assert!(!history.can_redo());
        }
    }

    #[test]
    fn subtree_and_incident_wires_return_in_interleaved_paint_order() {
        let mut leaf = node(4);
        leaf.parent = Some(NodeId(3));
        let mut child = node(3);
        child.parent = Some(NodeId(2));
        let mut flow = Flow::try_new(
            vec![leaf, node(1), child, node(5), node(2)],
            vec![edge(9, 1, 4), edge(7, 1, 5), edge(8, 3, 1)],
        )
        .unwrap();
        let mut history = History::new(1);
        let original = wires(&flow);
        apply(&mut history, &mut flow, Edit::Delete(vec![NodeId(2)]));
        for _ in 0..2 {
            assert_eq!(flow.nodes().len(), 2);
            assert_eq!(wires(&flow), [(EdgeId(7), wire(1, 5), 207)]);
            assert!(history.undo(&mut flow));
            assert_eq!(
                flow.nodes().iter().map(|n| n.data).collect::<Vec<_>>(),
                [104, 101, 103, 105, 102]
            );
            assert_eq!(flow.nodes()[0].parent, Some(NodeId(3)));
            assert_eq!(flow.nodes()[2].parent, Some(NodeId(2)));
            assert_eq!(wires(&flow), original);
            assert!(history.redo(&mut flow));
        }
    }

    #[test]
    fn stale_and_rejected_edits_keep_redo_but_a_new_commit_discards_it() {
        let mut flow = graph();
        let mut history = History::new(2);
        let stale = flow.revision();
        apply(&mut history, &mut flow, Edit::Disconnect(EdgeId(7)));
        assert!(history.undo(&mut flow));
        let base = flow.revision();
        assert_eq!(
            history.insert(&mut flow, stale, node(4), None),
            Err(FlowError::StaleRevision)
        );
        let bad = EditRequest {
            base,
            edit: Edit::Delete(vec![NodeId(99)]),
        };
        assert_eq!(
            history.apply(&mut flow, bad, None),
            Err(FlowError::MissingNode(NodeId(99)))
        );
        assert_eq!(flow.revision(), base);
        assert!(history.redo(&mut flow));
        assert!(flow.edges().is_empty());
        assert!(history.undo(&mut flow));
        apply(&mut history, &mut flow, Edit::Delete(vec![NodeId(3)]));
        assert!(!history.can_redo());
        assert!(!history.redo(&mut flow));
        assert_eq!(wires(&flow), [(EdgeId(7), wire(1, 2), 207)]);
    }

    #[test]
    fn direct_mutations_invalidate_replay_even_when_ids_match() {
        let mut flow = graph();
        let mut history = History::new(3);
        apply(&mut history, &mut flow, Edit::Disconnect(EdgeId(7)));
        apply(&mut history, &mut flow, Edit::Delete(vec![NodeId(2)]));
        assert!(history.undo(&mut flow));
        let request = EditRequest {
            base: flow.revision(),
            edit: Edit::Move(vec![(NodeId(2), Vec2::ZERO)]),
        };
        flow.apply(request, None).unwrap();
        let external = flow.revision();
        assert!(!history.redo(&mut flow));
        assert!(!history.undo(&mut flow));
        assert_eq!(flow.revision(), external);
        assert_eq!(flow.nodes()[1].position, Vec2::ZERO);
        assert!(flow.edges().is_empty());
    }

    #[test]
    fn bounded_journal_evicts_the_oldest_step_and_zero_disables_recording() {
        for limit in [0, 1] {
            let mut flow = graph();
            let mut history = History::new(limit);
            apply(&mut history, &mut flow, Edit::Disconnect(EdgeId(7)));
            apply(&mut history, &mut flow, Edit::Delete(vec![NodeId(3)]));
            assert_eq!(history.undo(&mut flow), limit == 1);
            assert_eq!(flow.nodes().len(), 2 + limit);
            assert!(!history.undo(&mut flow));
            assert!(flow.edges().is_empty());
        }
    }
}
