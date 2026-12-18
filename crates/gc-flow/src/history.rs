use std::{
    collections::{HashMap, HashSet, VecDeque},
    mem,
};

use crate::{
    Attachment, Connection, Edge, EdgeId, Edit, EditRequest, Flow, FlowError, Node, NodeId,
    Revision,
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
        let mut edges = Vec::new();
        if flow.edges().len() > edge_index {
            edges.push((edge_index, None));
        }
        self.record(
            flow,
            Delta::Structure {
                nodes: vec![(node_index, None)],
                edges,
                reconnect,
            },
        );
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

// A structural slot owns its payload only while it is absent from the document.
// Indices are in the larger of the two documents, in ascending paint order.
type Slots<T> = Vec<(usize, Option<T>)>;

enum Delta<N, E> {
    Edit(Edit),
    Structure {
        nodes: Slots<Node<N>>,
        edges: Slots<Edge<E>>,
        reconnect: Option<(usize, Connection)>,
    },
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
            Edit::Resize { node, .. } => Self::Edit(Edit::Resize {
                node: *node,
                size: flow.nodes().iter().find(|n| n.id == *node)?.size,
            }),
            Edit::Reconnect { edge, .. } => Self::Edit(Edit::Reconnect {
                edge: *edge,
                connection: previous_wire(flow, *edge)?.1,
            }),
            Edit::Connect(_) => Self::Structure {
                nodes: Vec::new(),
                edges: vec![(flow.edges().len(), None)],
                reconnect: None,
            },
            Edit::Disconnect(id) => {
                let index = flow.edges().iter().position(|edge| edge.id == *id)?;
                Self::Structure {
                    nodes: Vec::new(),
                    edges: vec![(index, Some(flow.edges()[index].clone()))],
                    reconnect: None,
                }
            }
            Edit::Delete(ids) => Self::deletion(flow, ids),
            Edit::InsertAt { .. } => return None,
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
            nodes: flow
                .nodes()
                .iter()
                .enumerate()
                .filter(|(_, node)| removed.contains(&node.id))
                .map(|(i, node)| (i, Some(node.clone())))
                .collect(),
            edges: flow
                .edges()
                .iter()
                .enumerate()
                .filter(|(_, edge)| {
                    let Connection { source, target } = edge.connection;
                    removed.contains(&source.node) || removed.contains(&target.node)
                })
                .map(|(i, edge)| (i, Some(edge.clone())))
                .collect(),
            reconnect: None,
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
                mut reconnect,
            } => {
                let empty = Flow::try_new(Vec::new(), Vec::new()).unwrap();
                let (mut ns, mut es) = mem::replace(flow, empty).into_parts();
                swap_slots(&mut ns, &mut nodes);
                swap_slots(&mut es, &mut edges);
                if let Some((i, connection)) = &mut reconnect {
                    mem::swap(&mut es[*i].connection, connection);
                }
                *flow = Flow::try_new(ns, es).expect("valid recorded structure");
                Self::Structure {
                    nodes,
                    edges,
                    reconnect,
                }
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
    let len = if slots[0].1.is_some() {
        items.len() + slots.len()
    } else {
        items.len() - slots.len()
    };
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
    use crate::{Endpoint, Handle, Role, Socket, Vec2};

    fn node(id: u64) -> Node<u64> {
        Node {
            shape: crate::NodeShape::Card,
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
