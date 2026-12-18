use std::collections::HashMap;

use smallvec::SmallVec;

use crate::{Flow, Role, WorkflowIssue, core::endpoint};

impl<N, E> Flow<N, E> {
    /// Report structural problems in document order, then handle order. Every target
    /// requires a wire; an unused output is legal. Check the document, not a scoped
    /// projection, so a wire crossing a group boundary still satisfies its target.
    pub fn workflow_issues(&self) -> Vec<WorkflowIssue> {
        let mut vertices = Vec::new();
        // A validated flow has no self-edges.
        if self.edges().len() >= 2 {
            let indices: HashMap<_, _> = self
                .nodes()
                .iter()
                .enumerate()
                .map(|(i, node)| (node.id, i))
                .collect();
            vertices.resize_with(self.nodes().len(), Vertex::default);
            for edge in self.edges() {
                let wire = edge.connection;
                vertices[indices[&wire.source.node]]
                    .outputs
                    .push(indices[&wire.target.node]);
            }
            mark_cycles(&mut vertices);
        }

        let mut issues = Vec::new();
        for (i, node) in self.nodes().iter().enumerate() {
            if vertices.get(i).is_some_and(|v| v.cyclic) {
                issues.push(WorkflowIssue {
                    node: node.id,
                    port: None,
                    message: "Dependency cycle".into(),
                });
            }
            for handle in &node.handles {
                if handle.role == Role::Target && self.degree(endpoint(node.id, handle)) == 0 {
                    issues.push(WorkflowIssue {
                        node: node.id,
                        port: Some(handle.key),
                        message: "Missing input".into(),
                    });
                }
            }
        }
        issues
    }
}

#[derive(Default)]
struct Vertex {
    outputs: SmallVec<[usize; 1]>,
    visit: usize,
    low: usize,
    active: bool,
    cyclic: bool,
}

// Iterative Tarjan: a node blocked by a cycle need not itself belong to one.
// `walk` holds the next edge of each DFS frame; `active` spans unfinished SCCs.
fn mark_cycles(vertices: &mut [Vertex]) {
    let mut visit = 0;
    let mut active = Vec::new();
    let mut walk = Vec::new();
    for root in 0..vertices.len() {
        if vertices[root].visit != 0 || vertices[root].outputs.is_empty() {
            continue;
        }
        walk.push((root, 0));
        while let Some((index, edge)) = walk.last_mut() {
            let i = *index;
            if vertices[i].visit == 0 {
                visit += 1;
                vertices[i].visit = visit;
                vertices[i].low = visit;
                vertices[i].active = true;
                active.push(i);
            }
            if let Some(&next) = vertices[i].outputs.get(*edge) {
                *edge += 1;
                if vertices[next].visit == 0 {
                    walk.push((next, 0));
                } else if vertices[next].active {
                    vertices[i].low = vertices[i].low.min(vertices[next].visit);
                }
                continue;
            }

            walk.pop();
            if let Some(&(parent, _)) = walk.last() {
                vertices[parent].low = vertices[parent].low.min(vertices[i].low);
            }
            if vertices[i].low == vertices[i].visit {
                let cyclic = active.last() != Some(&i);
                while let Some(member) = active.pop() {
                    vertices[member].active = false;
                    vertices[member].cyclic = cyclic;
                    if member == i {
                        break;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Connection, Edge, EdgeId, Endpoint, Flow, Handle, Node, NodeId, NodeShape, Role, Socket,
        Vec2,
    };

    fn card(id: u64, inputs: &[u32]) -> Node<()> {
        let output = Handle {
            socket: Socket(1),
            single: false,
            role: Role::Source,
            key: 0,
            offset: 0.5,
        };
        let mut handles = vec![output];
        handles.extend(inputs.iter().map(|&key| Handle {
            role: Role::Target,
            key,
            single: key == 0,
            ..output
        }));
        Node {
            id: NodeId(id),
            shape: NodeShape::Card,
            collapsed: false,
            kind: "Card".into(),
            parent: None,
            min_size: Vec2::new(20., 20.),
            position: Vec2::ZERO,
            size: Vec2::new(80., 60.),
            handles,
            data: (),
        }
    }

    fn wire(id: u64, from: u64, to: u64, key: u32) -> Edge<()> {
        Edge {
            id: EdgeId(id),
            connection: Connection {
                source: Endpoint {
                    node: NodeId(from),
                    role: Role::Source,
                    key: 0,
                },
                target: Endpoint {
                    node: NodeId(to),
                    role: Role::Target,
                    key,
                },
            },
            data: (),
        }
    }

    #[test]
    fn only_empty_targets_are_missing_in_document_and_handle_order() {
        let nodes = vec![card(8, &[7, 0, 2]), card(1, &[]), card(3, &[0])];
        let flow = Flow::try_new(nodes, vec![wire(1, 1, 8, 2)]).unwrap();
        let issues = flow.workflow_issues();
        assert_eq!(
            issues
                .iter()
                .map(|i| (i.node.0, i.port))
                .collect::<Vec<_>>(),
            [(8, Some(7)), (8, Some(0)), (3, Some(0))]
        );
    }

    #[test]
    fn cycles_include_relays_but_not_the_bridge_between_cycles_or_the_tail() {
        let mut relay = card(2, &[0]);
        relay.shape = NodeShape::Reroute;
        let nodes = vec![
            card(4, &[1]),
            relay,
            card(6, &[0]),
            card(3, &[0]),
            card(5, &[0]),
            card(1, &[0]),
        ];
        let edges = vec![
            wire(1, 1, 2, 0),
            wire(2, 2, 1, 0),
            wire(3, 2, 3, 0),
            wire(4, 3, 4, 1),
            wire(5, 4, 5, 0),
            wire(6, 5, 4, 1),
            wire(7, 5, 6, 0),
        ];
        let issues = Flow::try_new(nodes, edges).unwrap().workflow_issues();
        assert_eq!(
            issues
                .iter()
                .map(|i| (i.node.0, i.port))
                .collect::<Vec<_>>(),
            [(4, None), (2, None), (5, None), (1, None)]
        );
    }

    #[test]
    fn a_deep_chain_can_end_in_a_small_cycle() {
        const END: u64 = 4096;
        let mut nodes = vec![card(0, &[])];
        nodes.extend((1..=END).map(|id| card(id, &[1])));
        let mut edges: Vec<_> = (1..=END).map(|id| wire(id, id - 1, id, 1)).collect();
        edges.push(wire(END + 1, END, END - 1, 1));
        let issues = Flow::try_new(nodes, edges).unwrap().workflow_issues();
        assert_eq!(
            issues.iter().map(|i| i.node.0).collect::<Vec<_>>(),
            [END - 1, END]
        );
    }
}
