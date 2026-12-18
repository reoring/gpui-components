use std::collections::HashSet;

use crate::{
    Change, Connection, Edge, EdgeId, Endpoint, Flow, FlowError, HEADER_HEIGHT, Handle, Node,
    NodeId, NodeShape, Rect, Role, Socket, Vec2,
};

const GROUP_MARGIN: Vec2 = Vec2::new(24., 24.);

impl<N, E> Flow<N, E> {
    /// Offset from a group's top left to its content, below the header and padding.
    pub const GROUP_INSET: Vec2 = Vec2::new(GROUP_MARGIN.x, GROUP_MARGIN.y + HEADER_HEIGHT);

    /// Frame selected sibling roots in their common parent's coordinate space.
    pub fn plan_group(
        &self,
        selection: &HashSet<NodeId>,
        id: NodeId,
        data: N,
    ) -> Result<Change<N, E>, FlowError> {
        if self.node(id).is_some() || selection.iter().any(|&id| self.node(id).is_none()) {
            return Err(FlowError::InvalidStructure);
        }
        let mut change = Change::new(self.revision());
        let mut parent = None;
        let mut bounds: Option<Rect> = None;
        'selected: for node in self.nodes().iter().filter(|n| selection.contains(&n.id)) {
            // Once a root is known, its siblings share the same unselected ancestors.
            if node.parent != parent {
                let mut ancestor = node.parent;
                while let Some(id) = ancestor {
                    if selection.contains(&id) {
                        continue 'selected;
                    }
                    ancestor = self.node(id).unwrap().parent;
                }
                if bounds.is_some() {
                    return Err(FlowError::InvalidStructure);
                }
                parent = node.parent;
            }
            let rect = Rect::new(node.position, node.position + node.size);
            bounds = Some(bounds.map_or(rect, |b| b.union(rect)));
            change.reparent.push((node.id, Some(id), node.position));
        }
        if change.reparent.len() < 2 {
            return Err(FlowError::InvalidStructure);
        }
        let bounds = bounds.unwrap();
        let position = bounds.min - Self::GROUP_INSET;
        for (_, _, local) in &mut change.reparent {
            *local -= position;
        }
        change.add.nodes.push(Node {
            shape: NodeShape::Group,
            collapsed: false,
            id,
            kind: "Group".into(),
            parent,
            min_size: Self::GROUP_INSET + GROUP_MARGIN,
            position,
            size: bounds.size() + Self::GROUP_INSET + GROUP_MARGIN,
            handles: Vec::new(),
            data,
        });
        Ok(change)
    }

    /// Remove only the frame; descendants below its direct children keep their offsets.
    pub fn plan_ungroup(&self, id: NodeId) -> Result<Change<N, E>, FlowError> {
        let group = self
            .node(id)
            .filter(|n| n.shape == NodeShape::Group)
            .ok_or(FlowError::InvalidStructure)?;
        let mut change = Change::new(self.revision());
        change.remove_nodes.push(id);
        for node in self.nodes().iter().filter(|n| n.parent == Some(id)) {
            change
                .reparent
                .push((node.id, group.parent, group.position + node.position));
        }
        Ok(change)
    }

    /// Split a wire at a world-space point, retaining its ID and payload downstream.
    pub fn plan_reroute(
        &self,
        edge: EdgeId,
        at: Vec2,
        id: NodeId,
        data: N,
        upstream_id: EdgeId,
        upstream_data: E,
    ) -> Result<Change<N, E>, FlowError> {
        if self.node(id).is_some()
            || self.edge(upstream_id).is_some()
            || !at.x.is_finite()
            || !at.y.is_finite()
        {
            return Err(FlowError::InvalidStructure);
        }
        let Connection { source, target } = self
            .edge(edge)
            .ok_or(FlowError::InvalidStructure)?
            .connection;
        let parent = self
            .node(source.node)
            .unwrap()
            .parent
            .filter(|&p| self.node(target.node).unwrap().parent == Some(p));
        let origin = parent.map_or(Vec2::ZERO, |p| self.world_position(p).unwrap());
        let size = Vec2::new(44., 24.);
        let input = Handle {
            socket: match self.handle(source).unwrap().socket {
                Socket(0) => self.handle(target).unwrap().socket,
                socket => socket,
            },
            role: Role::Target,
            single: true,
            key: 0,
            offset: 0.5,
        };
        let output = Handle {
            role: Role::Source,
            single: false,
            ..input
        };
        let mut change = Change::new(self.revision());
        change.add.nodes.push(Node {
            shape: NodeShape::Reroute,
            collapsed: false,
            id,
            kind: "Reroute".into(),
            parent,
            min_size: size,
            position: at - origin - size * 0.5,
            size,
            handles: vec![input, output],
            data,
        });
        let endpoint = |role| Endpoint {
            node: id,
            role,
            key: 0,
        };
        change.add.edges.push(Edge {
            id: upstream_id,
            connection: Connection {
                source,
                target: endpoint(Role::Target),
            },
            data: upstream_data,
        });
        change.reconnect.push((
            edge,
            Connection {
                source: endpoint(Role::Source),
                target,
            },
        ));
        Ok(change)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Data(&'static str);

    fn card(id: u64, parent: Option<u64>, x: f32, y: f32) -> Node<Data> {
        Node {
            shape: NodeShape::Card,
            collapsed: false,
            id: NodeId(id),
            kind: "Card".into(),
            parent: parent.map(NodeId),
            min_size: Vec2::new(80., 60.),
            position: Vec2::new(x, y),
            size: Vec2::new(80., 60.),
            handles: Vec::new(),
            data: Data("card"),
        }
    }

    fn nested() -> Flow<Data, Data> {
        let mut group = card(2, Some(1), -180., -150.);
        group.shape = NodeShape::Group;
        let nodes = vec![
            card(4, Some(3), 500., 520.),
            card(3, Some(2), 20., 40.),
            group,
            card(5, Some(1), -60., -100.),
            card(1, None, -400., -300.),
        ];
        Flow::try_new(nodes, vec![]).unwrap()
    }

    #[test]
    fn grouping_skips_selected_grandchildren_and_preserves_world_positions() {
        let flow = nested();
        let selection = HashSet::from([NodeId(4), NodeId(5), NodeId(2)]);
        let plan = flow
            .plan_group(&selection, NodeId(6), Data("frame"))
            .unwrap();
        let frame = &plan.add.nodes[0];
        assert_eq!(plan.base, flow.revision());
        assert_eq!(frame.parent, Some(NodeId(1)));
        assert_eq!(frame.shape, NodeShape::Group);
        assert!(frame.position.x < -180. && frame.position.y + HEADER_HEIGHT < -150.);
        let far = frame.position + frame.size;
        assert!(far.x > 20. && far.x < 500. && far.y > -40. && far.y < 520.);
        let origin = flow.world_position(NodeId(1)).unwrap() + frame.position;
        assert_eq!(plan.reparent.len(), 2);
        for (&(id, parent, local), expected) in plan.reparent.iter().zip([NodeId(2), NodeId(5)]) {
            assert_eq!((id, parent), (expected, Some(frame.id)));
            assert_eq!(Some(origin + local), flow.world_position(id));
        }
    }

    #[test]
    fn grouping_requires_two_roots_with_the_same_parent() {
        let flow = nested();
        for selection in [[2, 4], [3, 5], [1, 5], [2, 99]] {
            assert!(matches!(
                flow.plan_group(&selection.map(NodeId).into(), NodeId(6), Data("frame")),
                Err(FlowError::InvalidStructure)
            ));
        }
    }

    #[test]
    fn ungroup_promotes_only_direct_children_in_parent_coordinates() {
        let flow = nested();
        let plan = flow.plan_ungroup(NodeId(2)).unwrap();
        assert_eq!(plan.remove_nodes, [NodeId(2)]);
        assert_eq!(
            plan.reparent,
            [(NodeId(3), Some(NodeId(1)), Vec2::new(-160., -110.))]
        );
        assert!(matches!(
            flow.plan_ungroup(NodeId(1)),
            Err(FlowError::InvalidStructure)
        ));
    }

    #[test]
    fn reroute_keeps_named_ends_and_centers_in_shared_parent_or_world() {
        let source = Endpoint {
            node: NodeId(3),
            role: Role::Source,
            key: 7,
        };
        let target = Endpoint {
            node: NodeId(4),
            role: Role::Target,
            key: 9,
        };
        let at = Vec2::new(-180., -110.);
        for (from, to, parent) in [(8, 0, Some(2)), (0, 8, Some(1))] {
            let mut a = card(3, Some(2), -100., 10.);
            let mut b = card(4, parent, 100., 10.);
            let port = |ep: Endpoint, socket| Handle {
                role: ep.role,
                key: ep.key,
                socket: Socket(socket),
                single: ep.role == Role::Target,
                offset: 0.25,
            };
            a.handles.push(port(source, from));
            b.handles.push(port(target, to));
            let nodes = vec![
                a,
                b,
                card(2, Some(1), 30., 70.),
                card(1, None, -250., -200.),
            ];
            let edge = Edge {
                id: EdgeId(1),
                connection: Connection { source, target },
                data: Data("downstream"),
            };
            let flow = Flow::try_new(nodes, vec![edge]).unwrap();
            let id = NodeId(5);
            let plan = flow
                .plan_reroute(
                    EdgeId(1),
                    at,
                    id,
                    Data("relay"),
                    EdgeId(2),
                    Data("upstream"),
                )
                .unwrap();
            let relay = &plan.add.nodes[0];
            assert_eq!(relay.shape, NodeShape::Reroute);
            assert_eq!(relay.parent, (parent == Some(2)).then_some(NodeId(2)));
            let origin = relay
                .parent
                .map_or(Vec2::ZERO, |p| flow.world_position(p).unwrap());
            assert_eq!(origin + relay.position + relay.size * 0.5, at);
            assert_eq!(relay.size, Vec2::new(44., 24.));
            assert_eq!(relay.min_size, relay.size);
            let input = Endpoint {
                node: id,
                role: Role::Target,
                key: 0,
            };
            let output = Endpoint {
                role: Role::Source,
                ..input
            };
            for (handle, ep) in relay.handles.iter().zip([input, output]) {
                assert_eq!(
                    *handle,
                    Handle {
                        offset: 0.5,
                        ..port(ep, 8)
                    }
                );
            }
            let upstream = &plan.add.edges[0];
            assert_eq!((upstream.id, upstream.data.0), (EdgeId(2), "upstream"));
            assert_eq!(
                upstream.connection,
                Connection {
                    source,
                    target: input
                }
            );
            assert_eq!(
                plan.reconnect,
                [(
                    EdgeId(1),
                    Connection {
                        source: output,
                        target
                    }
                )]
            );
            assert!(plan.remove_edges.is_empty());
        }
    }
}
