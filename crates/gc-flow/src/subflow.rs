use std::collections::{HashMap, HashSet};

use smallvec::SmallVec;

use crate::{Connection, Flow, FlowError, NodeId, NodeShape, Subflow};

impl<N, E> Flow<N, E> {
    /// Resolve a runnable group's boundary and dependencies in O(nodes + edges).
    /// Only nested group frames expand membership. An imported producer does not
    /// bring its siblings or its other consumers into the run.
    pub fn subflow(&self, group: NodeId) -> Result<Subflow, FlowError> {
        if self.node(group).ok_or(FlowError::MissingNode(group))?.shape != NodeShape::Group {
            return Err(FlowError::InvalidStructure);
        }
        let mut frames = HashSet::from([group]);
        let mut members = HashSet::new();
        for &id in self.parents_first() {
            let node = self.node(id).unwrap();
            if node.parent.is_some_and(|parent| frames.contains(&parent)) {
                if node.shape == NodeShape::Group {
                    frames.insert(id);
                } else {
                    members.insert(id);
                }
            }
        }
        if members.is_empty() {
            return Err(FlowError::InvalidStructure);
        }

        // Classify by membership, not by the dependency closure: an exported
        // wire can re-enter the group through a producer outside its frame.
        let mut inputs = Vec::new();
        let mut outputs = Vec::new();
        let mut pending = Vec::new();
        for edge in self.edges() {
            let Connection { source, target } = edge.connection;
            match (
                members.contains(&source.node),
                members.contains(&target.node),
            ) {
                (false, true) => {
                    inputs.push(edge.id);
                    pending.push(source.node);
                }
                (true, false) => outputs.push(edge.id),
                _ => {}
            }
        }

        let mut required = members.clone();
        if !pending.is_empty() {
            let mut upstream = HashMap::<NodeId, SmallVec<[NodeId; 1]>>::new();
            for edge in self.edges() {
                let Connection { source, target } = edge.connection;
                if !members.contains(&target.node) {
                    upstream.entry(target.node).or_default().push(source.node);
                }
            }
            while let Some(id) = pending.pop() {
                if required.insert(id)
                    && let Some(producers) = upstream.get(&id)
                {
                    pending.extend(producers.iter().copied());
                }
            }
        }
        Ok(Subflow {
            group,
            members,
            required,
            inputs,
            outputs,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NodeShape::{Card, Group, Reroute};
    use crate::{Edge, EdgeId, Endpoint, Handle, Node, Role, Socket, Vec2};

    fn node(id: u64, shape: NodeShape, parent: Option<u64>) -> Node<()> {
        let input = Handle {
            role: Role::Target,
            socket: Socket(1),
            key: 0,
            offset: 0.5,
            single: shape == Reroute,
        };
        let output = Handle {
            role: Role::Source,
            single: false,
            ..input
        };
        Node {
            id: NodeId(id),
            shape,
            parent: parent.map(NodeId),
            kind: String::new(),
            collapsed: false,
            position: Vec2::ZERO,
            size: Vec2::new(80., 60.),
            min_size: Vec2::new(1., 1.),
            handles: if shape == Group {
                vec![]
            } else {
                vec![input, output]
            },
            data: (),
        }
    }

    fn edge(id: u64, source: u64, target: u64) -> Edge<()> {
        let endpoint = |node, role| Endpoint {
            node: NodeId(node),
            role,
            key: 0,
        };
        Edge {
            id: EdgeId(id),
            connection: Connection {
                source: endpoint(source, Role::Source),
                target: endpoint(target, Role::Target),
            },
            data: (),
        }
    }

    #[test]
    fn nested_boundaries_follow_document_order_not_dependency_or_id_order() {
        let flow = Flow::try_new(
            vec![
                node(3, Card, Some(2)),
                node(4, Reroute, Some(2)),
                node(5, Card, Some(2)), // isolated source
                node(2, Group, Some(1)),
                node(6, Card, Some(1)),
                node(1, Group, None),
                node(7, Card, Some(8)),
                node(8, Group, None),
                node(9, Card, Some(8)),
                node(10, Card, Some(8)),
                node(11, Card, None),
            ],
            vec![
                edge(91, 9, 4),
                edge(22, 4, 3),
                edge(82, 6, 3),
                edge(51, 3, 11),
                edge(70, 10, 9),
                edge(33, 9, 6),
                edge(25, 9, 3),
                edge(11, 6, 7),
                edge(12, 9, 7),
            ],
        )
        .unwrap();
        let outer = flow.subflow(NodeId(1)).unwrap();
        assert_eq!(outer.members, HashSet::from([3, 4, 5, 6].map(NodeId)));
        assert_eq!(
            outer.required,
            HashSet::from([3, 4, 5, 6, 9, 10].map(NodeId))
        );
        assert_eq!(outer.inputs, [91, 33, 25].map(EdgeId));
        assert_eq!(outer.outputs, [51, 11].map(EdgeId));

        let inner = flow.subflow(NodeId(2)).unwrap();
        assert_eq!(inner.members, HashSet::from([3, 4, 5].map(NodeId)));
        assert_eq!(inner.required, outer.required);
        assert_eq!(inner.inputs, [91, 82, 25].map(EdgeId));
        assert_eq!(inner.outputs, [51].map(EdgeId));
    }

    #[test]
    fn external_cycles_terminate_and_reentry_preserves_both_boundary_wires() {
        let flow = Flow::try_new(
            vec![
                node(1, Group, None),
                node(2, Card, Some(1)),
                node(3, Card, None),
                node(4, Card, None),
                node(5, Card, Some(1)),
            ],
            vec![edge(1, 2, 3), edge(2, 3, 4), edge(3, 4, 3), edge(4, 4, 5)],
        )
        .unwrap();
        let scope = flow.subflow(NodeId(1)).unwrap();
        assert_eq!(scope.required, HashSet::from([2, 3, 4, 5].map(NodeId)));
        assert_eq!(scope.inputs, [EdgeId(4)]);
        assert_eq!(scope.outputs, [EdgeId(1)]);
    }

    #[test]
    fn rejects_missing_nodes_cards_and_frames_without_executable_descendants() {
        let flow = Flow::<_, ()>::try_new(
            vec![
                node(1, Group, None),
                node(2, Group, Some(1)),
                node(3, Card, None),
            ],
            vec![],
        )
        .unwrap();
        for id in [1, 2, 3] {
            assert_eq!(
                flow.subflow(NodeId(id)).unwrap_err(),
                FlowError::InvalidStructure
            );
        }
        assert_eq!(
            flow.subflow(NodeId(4)).unwrap_err(),
            FlowError::MissingNode(NodeId(4))
        );
    }
}
