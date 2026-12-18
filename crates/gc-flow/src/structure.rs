use std::collections::HashSet;

use crate::{
    Change, Connection, Edge, EdgeId, Endpoint, Flow, FlowError, HEADER_HEIGHT, Handle, Node,
    NodeId, NodeShape, Rect, Role, Socket, Vec2,
};

const GROUP_MARGIN: Vec2 = Vec2::new(24., 24.);

fn split_connection(connection: Connection, via: NodeId) -> (Connection, Connection) {
    let endpoint = |role| Endpoint {
        node: via,
        role,
        key: 0,
    };
    (
        Connection {
            source: connection.source,
            target: endpoint(Role::Target),
        },
        Connection {
            source: endpoint(Role::Source),
            target: connection.target,
        },
    )
}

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

    /// Insert a typed unary card for an incompatible connection in one structural edit.
    /// On reconnect, `downstream` is unused: the original wire keeps its ID and data.
    pub fn plan_conversion(
        &self,
        connection: Connection,
        edge: Option<EdgeId>,
        converter: Node<N>,
        upstream: EdgeId,
        downstream: EdgeId,
        data: E,
    ) -> Result<Change<N, E>, FlowError>
    where
        E: Clone,
    {
        let (from, to) = self
            .required_conversion(connection, edge)?
            .ok_or(FlowError::InvalidStructure)?;
        if self.node(converter.id).is_some()
            || self.edge(upstream).is_some()
            || (edge.is_none() && (downstream == upstream || self.edge(downstream).is_some()))
            || converter.shape != NodeShape::Card
            || converter.handles.len() != 2
            || !converter
                .handles
                .iter()
                .any(|h| h.role == Role::Target && h.key == 0 && h.single && h.socket == from)
            || !converter
                .handles
                .iter()
                .any(|h| h.role == Role::Source && h.key == 0 && h.socket == to)
        {
            return Err(FlowError::InvalidStructure);
        }

        let (incoming, outgoing) = split_connection(connection, converter.id);
        let mut change = Change::new(self.revision());
        change.add.nodes.push(converter);
        let first = Edge {
            id: upstream,
            connection: incoming,
            data,
        };
        if let Some(id) = edge {
            change.add.edges.push(first);
            change.reconnect.push((id, outgoing));
        } else {
            let second = Edge {
                id: downstream,
                connection: outgoing,
                data: first.data.clone(),
            };
            change.add.edges.extend([first, second]);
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
        let (incoming, outgoing) = split_connection(Connection { source, target }, id);
        change.add.edges.push(Edge {
            id: upstream_id,
            connection: incoming,
            data: upstream_data,
        });
        change.reconnect.push((edge, outgoing));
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

    fn unary(id: u64, input: u32, output: u32) -> Node<&'static str> {
        let mut node = card(id, None, 100. * id as f32, 0.).map_data(|data| data.0);
        for (role, socket) in [(Role::Source, output), (Role::Target, input)] {
            node.handles.push(Handle {
                role,
                socket: Socket(socket),
                key: 0,
                single: role == Role::Target,
                offset: 0.5,
            });
        }
        node
    }

    fn link(source: u64, target: u64) -> Connection {
        let port = |id, role| Endpoint {
            node: NodeId(id),
            role,
            key: 0,
        };
        Connection {
            source: port(source, Role::Source),
            target: port(target, Role::Target),
        }
    }

    #[test]
    fn fresh_and_redirected_conversions_are_one_reversible_change() {
        for previous in [None, Some(link(3, 2)), Some(link(1, 3))] {
            let existing = previous.map(|_| EdgeId(10));
            let edges = previous
                .into_iter()
                .map(|connection| Edge {
                    id: EdgeId(10),
                    connection,
                    data: "original",
                })
                .collect();
            let nodes = vec![unary(1, 1, 1), unary(2, 2, 2), unary(3, 1, 2)];
            let mut flow = Flow::try_new(nodes, edges).unwrap();
            let mut history = crate::History::new(2);
            let plan = |flow: &Flow<_, _>| {
                flow.plan_conversion(
                    link(1, 2),
                    existing,
                    unary(4, 1, 2),
                    EdgeId(11),
                    EdgeId(12),
                    "new",
                )
                .unwrap()
            };
            let change = plan(&flow);
            let stale = plan(&flow);
            let check = |flow: &Flow<&str, &str>| {
                assert_eq!(flow.node(NodeId(4)).unwrap().handles[1].socket, Socket(1));
                assert_eq!(flow.edges().len(), 2);
                let first = flow.edge(EdgeId(11)).unwrap();
                assert_eq!((first.connection, first.data), (link(1, 4), "new"));
                let last = flow.edge(existing.unwrap_or(EdgeId(12))).unwrap();
                assert_eq!(last.connection, link(4, 2));
                assert_eq!(
                    last.data,
                    if existing.is_some() {
                        "original"
                    } else {
                        "new"
                    }
                );
            };
            history.change(&mut flow, change).unwrap();
            check(&flow);
            assert!(history.undo(&mut flow));
            assert!(!history.can_undo());
            assert!(flow.node(NodeId(4)).is_none());
            assert!(flow.edge(EdgeId(11)).is_none());
            assert!(flow.edge(EdgeId(12)).is_none());
            assert_eq!(flow.edge(EdgeId(10)).map(|e| e.connection), previous);
            assert_eq!(
                history.change(&mut flow, stale),
                Err(FlowError::StaleRevision)
            );
            assert!(history.redo(&mut flow));
            check(&flow);
        }
    }

    #[test]
    fn conversion_cannot_bypass_endpoint_or_converter_constraints() {
        let flow = Flow::try_new(
            vec![unary(1, 1, 1), unary(2, 2, 2), unary(3, 1, 2)],
            vec![
                Edge {
                    id: EdgeId(10),
                    connection: link(3, 2),
                    data: (),
                },
                Edge {
                    id: EdgeId(11),
                    connection: link(1, 3),
                    data: (),
                },
            ],
        )
        .unwrap();
        let plan = |connection, edge, converter| {
            flow.plan_conversion(connection, edge, converter, EdgeId(12), EdgeId(13), ())
        };
        let c = link(1, 2);
        let old = Some(EdgeId(10));
        let converter = || unary(4, 1, 2);
        let reversed = Connection {
            source: c.target,
            target: c.source,
        };
        assert!(matches!(
            plan(reversed, old, converter()),
            Err(FlowError::WrongDirection(_))
        ));
        assert!(matches!(
            plan(link(3, 3), None, converter()),
            Err(FlowError::SameNode(_))
        ));
        for edge in [None, Some(EdgeId(11))] {
            assert!(matches!(
                plan(c, edge, converter()),
                Err(FlowError::OccupiedInput(_))
            ));
        }
        assert!(matches!(
            plan(link(2, 1), Some(EdgeId(11)), unary(4, 2, 1)),
            Err(FlowError::InvalidReconnect(EdgeId(11)))
        ));
        assert!(matches!(
            plan(c, Some(EdgeId(99)), converter()),
            Err(FlowError::MissingEdge(EdgeId(99)))
        ));
        let mut many = converter();
        many.handles[1].single = false;
        let mut named = converter();
        named.handles[0].key = 1;
        let mut extra = converter();
        extra.handles.push(named.handles[0]);
        for bad in [
            many,
            named,
            extra,
            unary(4, 2, 1),
            unary(4, 0, 2),
            unary(4, 1, 0),
        ] {
            assert!(matches!(
                plan(c, old, bad),
                Err(FlowError::InvalidStructure)
            ));
        }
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
