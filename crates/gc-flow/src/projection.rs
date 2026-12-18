use std::collections::HashMap;

use crate::{
    Connection, Edge, Edit, EditRequest, Endpoint, Flow, FlowError, GroupPort, Handle, Node,
    NodeId, NodeShape, Revision, Role, Vec2, core::endpoint,
};

/// The visible graph for one document revision and drill-down scope. Use the view for
/// interaction and geometry only; translate edits before committing to the source.
#[derive(Debug)]
pub struct Projection<N, E> {
    revision: Option<Revision>,
    scope: Option<NodeId>,
    flow: Option<Flow<N, E>>,
    owners: HashMap<NodeId, NodeId>,
    groups: HashMap<NodeId, Vec<GroupPort>>,
    proxies: HashMap<Endpoint, Endpoint>,
}

impl<N, E> Default for Projection<N, E> {
    fn default() -> Self {
        Self {
            revision: None,
            scope: None,
            flow: None,
            owners: HashMap::new(),
            groups: HashMap::new(),
            proxies: HashMap::new(),
        }
    }
}

impl<N, E> Projection<N, E> {
    /// Borrow the original graph for an unfolded root or if the cache is stale.
    pub fn view<'a>(&'a self, source: &'a Flow<N, E>) -> &'a Flow<N, E> {
        if self.revision == Some(source.revision()) {
            self.flow.as_ref().unwrap_or(source)
        } else {
            source
        }
    }

    pub fn is_composite(&self, id: NodeId) -> bool {
        self.groups.contains_key(&id)
    }

    /// Document order, then handle order, independent of edge order and fan-out.
    pub fn ports(&self, id: NodeId) -> &[GroupPort] {
        self.groups.get(&id).map_or(&[], Vec::as_slice)
    }

    /// Map a document node to itself or its outermost visible compact ancestor.
    /// Nodes outside the entered group (including the frame itself) are not shown.
    pub fn project_node(&self, id: NodeId) -> Option<NodeId> {
        if self.scope.is_none() && self.groups.is_empty() {
            Some(id)
        } else {
            self.owners.get(&id).copied()
        }
    }

    /// Map a document endpoint to its visible socket, if exposed in this scope.
    pub fn project_endpoint(&self, ep: Endpoint) -> Option<Endpoint> {
        if self.project_node(ep.node)? == ep.node {
            Some(ep)
        } else {
            self.proxies.get(&ep).copied()
        }
    }

    /// Resolve a compact socket to its original leaf; ordinary sockets pass through.
    pub fn resolve(&self, ep: Endpoint) -> Endpoint {
        self.ports(ep.node)
            .get(ep.key as usize)
            .filter(|port| port.proxy == ep)
            .map_or(ep, |port| port.leaf)
    }

    /// Accept current document commands as-is. A view command must name the exact
    /// prepared revision, since the same group may expose different sockets later.
    pub fn translate(
        &self,
        source: &Flow<N, E>,
        mut request: EditRequest,
    ) -> Result<EditRequest, FlowError> {
        if request.base == source.revision() {
            return Ok(request);
        }
        let view = self.view(source);
        if request.base != view.revision() {
            return Err(FlowError::StaleRevision);
        }
        let visible = |id| view.node(id).ok_or(FlowError::MissingNode(id));
        let resolve = |connection: Connection| Connection {
            source: self.resolve(connection.source),
            target: self.resolve(connection.target),
        };
        match &mut request.edit {
            Edit::Move(moves) => {
                let origin = self.scope.and_then(|id| source.world_position(id));
                for (id, position) in moves {
                    if visible(*id)?.parent.is_none()
                        && let Some(origin) = origin
                    {
                        *position -= origin;
                    }
                }
            }
            Edit::Collapse { node, collapsed } => {
                visible(*node)?;
                if self.is_composite(*node) {
                    // The synthetic card itself is never folded. Its disclosure
                    // control opens the underlying group, not a second card fold.
                    *collapsed = false;
                }
            }
            Edit::Resize { node, .. } => {
                visible(*node)?;
                if self.is_composite(*node) {
                    return Err(FlowError::InvalidGeometry(*node));
                }
            }
            Edit::Delete(ids) => {
                for &id in ids.iter() {
                    visible(id)?;
                }
            }
            Edit::Disconnect(id) => {
                view.edge(*id).ok_or(FlowError::MissingEdge(*id))?;
            }
            Edit::Connect(connection) => {
                view.validate_connection(*connection, None)?;
                *connection = resolve(*connection);
                // A fresh drop can take over a single input whose old wire is
                // hidden by the scope. Preserve its identity and payload.
                if let Some(edge) = source.incoming_single(connection.target) {
                    request.edit = Edit::Reconnect {
                        edge: edge.id,
                        connection: *connection,
                    };
                }
            }
            Edit::Reconnect { edge, connection } => {
                view.validate_connection(*connection, Some(*edge))?;
                *connection = resolve(*connection);
            }
            Edit::Convert { connection, edge } => {
                view.required_conversion(*connection, *edge)?
                    .ok_or(FlowError::InvalidStructure)?;
                *connection = resolve(*connection);
                if edge.is_none() {
                    *edge = source.incoming_single(connection.target).map(|old| old.id);
                }
            }
            Edit::InsertAt { wire, .. } => {
                if let Some(wire) = wire {
                    let fixed = wire.fixed;
                    view.handle(fixed).ok_or(FlowError::MissingHandle(fixed))?;
                    if let Some(id) = wire.edge {
                        let old = view.edge(id).ok_or(FlowError::MissingEdge(id))?.connection;
                        if fixed != old.source && fixed != old.target {
                            return Err(FlowError::InvalidReconnect(id));
                        }
                    }
                    wire.fixed = self.resolve(fixed);
                    if wire.edge.is_none() {
                        wire.edge = source.incoming_single(wire.fixed).map(|edge| edge.id);
                    }
                }
            }
        }
        request.base = source.revision();
        Ok(request)
    }

    // Resolve ancestry in one parent-first walk. Paint and socket order below
    // still follow the original document, even when children precede parents.
    fn classify(&mut self, source: &Flow<N, E>) -> usize {
        let mut visible = 0;
        for &id in source.parents_first() {
            let node = source.node(id).unwrap();
            let owner = if node.parent == self.scope {
                id
            } else if let Some(&parent) = node.parent.and_then(|p| self.owners.get(&p)) {
                if self.is_composite(parent) {
                    parent
                } else {
                    id
                }
            } else {
                continue;
            };
            self.owners.insert(id, owner);
            if owner == id {
                visible += 1;
                if node.shape == NodeShape::Group && node.collapsed {
                    self.groups.insert(id, Vec::new());
                }
            }
        }
        visible
    }

    fn collect_ports(&mut self, source: &Flow<N, E>) -> Result<(), FlowError> {
        let mut internal = HashMap::<Endpoint, usize>::new();
        for edge in source.edges() {
            let Connection { source, target } = edge.connection;
            if let Some(owner) = self.owners.get(&target.node)
                && self.owners.get(&source.node) == Some(owner)
            {
                *internal.entry(target).or_default() += 1;
            }
        }
        for node in source.nodes() {
            let Some(&owner) = self.owners.get(&node.id) else {
                continue;
            };
            if owner == node.id {
                continue;
            }
            let ports = self.groups.get_mut(&owner).unwrap();
            for handle in &node.handles {
                let leaf = endpoint(node.id, handle);
                // Outputs always permit fan-out. An input fed exclusively from
                // inside is private; a many-wire input may also have imports.
                if handle.role == Role::Target
                    && internal
                        .get(&leaf)
                        .is_some_and(|&n| n == source.degree(leaf))
                {
                    continue;
                }
                let proxy = Endpoint {
                    node: owner,
                    role: leaf.role,
                    key: u32::try_from(ports.len()).map_err(|_| FlowError::InvalidStructure)?,
                };
                self.proxies.insert(leaf, proxy);
                ports.push(GroupPort {
                    proxy,
                    leaf,
                    socket: handle.socket,
                });
            }
        }
        Ok(())
    }
}

impl<N: Clone, E: Clone> Projection<N, E> {
    /// Rebuild only on a document edit or scope change. Entering a group ignores
    /// its own fold and its ancestors' folds, but honors folds below it.
    pub fn prepare(&mut self, source: &Flow<N, E>, scope: Option<NodeId>) -> Result<(), FlowError> {
        let revision = Some(source.revision());
        if self.revision == revision && self.scope == scope {
            return Ok(());
        }
        let mut next = Self {
            revision,
            scope,
            ..Self::default()
        };
        if let Some(id) = scope {
            if source.node(id).ok_or(FlowError::MissingNode(id))?.shape != NodeShape::Group {
                return Err(FlowError::InvalidStructure);
            }
        } else if !source
            .nodes()
            .iter()
            .any(|n| n.shape == NodeShape::Group && n.collapsed)
        {
            *self = next;
            return Ok(());
        }

        let visible = next.classify(source);
        if !next.groups.is_empty() {
            next.collect_ports(source)?;
        }
        let mut nodes = Vec::with_capacity(visible);
        for node in source.nodes() {
            if next.project_node(node.id) != Some(node.id) {
                continue;
            }
            let mut node = node.clone();
            if scope.is_some() && node.parent == scope {
                node.position = source.world_position(node.id).unwrap();
                node.parent = None;
            }
            if let Some(ports) = next.groups.get(&node.id) {
                compact(&mut node, ports, source);
            }
            nodes.push(node);
        }

        let mut edges = Vec::new();
        let mut reserved = Vec::new();
        for edge in source.edges() {
            let c = edge.connection;
            let Some(target) = next.project_endpoint(c.target) else {
                continue;
            };
            let Some(from) = next.project_endpoint(c.source) else {
                if source.handle(c.target).unwrap().single {
                    reserved.push(target);
                }
                continue;
            };
            if from.node != target.node {
                edges.push(Edge {
                    id: edge.id,
                    connection: Connection {
                        source: from,
                        target,
                    },
                    data: edge.data.clone(),
                });
            }
        }
        let mut flow = Flow::try_new(nodes, edges)?;
        flow.inherit_document(source);
        for input in reserved {
            flow.reserve_external_input(input);
        }
        next.flow = Some(flow);
        *self = next;
        Ok(())
    }
}

fn compact<N, E>(node: &mut Node<N>, ports: &[GroupPort], source: &Flow<N, E>) {
    let outputs = ports
        .iter()
        .filter(|p| p.proxy.role == Role::Source)
        .count();
    let rows = outputs.max(ports.len() - outputs).max(1);
    let height = 52. + 40. * rows as f32;
    node.shape = NodeShape::Card;
    node.collapsed = false;
    node.size = Vec2::new(280., height);
    node.min_size = node.size;
    let (mut left, mut right) = (0usize, 0usize);
    node.handles.extend(ports.iter().map(|port| {
        let row = match port.proxy.role {
            Role::Target => &mut left,
            Role::Source => &mut right,
        };
        let offset = (60. + 40. * *row as f32) / height;
        *row += 1;
        Handle {
            key: port.proxy.key,
            offset,
            ..*source.handle(port.leaf).unwrap()
        }
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NodeShape::{Card, Group};
    use crate::{
        Attachment, EdgeId, FlowState, Fragment, History, Press, Route, Scene, Socket, Viewport,
        Wire,
    };

    type Document = Flow<u64, u64>;

    fn input(id: u64) -> Endpoint {
        Endpoint {
            node: NodeId(id),
            role: Role::Target,
            key: 17,
        }
    }

    fn output(id: u64) -> Endpoint {
        Endpoint {
            role: Role::Source,
            ..input(id)
        }
    }

    fn node(id: u64, parent: Option<u64>, x: f32, shape: NodeShape) -> Node<u64> {
        let size = if shape == Group {
            Vec2::new(1400., 400.)
        } else {
            Vec2::new(100., 80.)
        };
        let mut node = Node {
            id: NodeId(id),
            parent: parent.map(NodeId),
            position: Vec2::new(x, 20.),
            shape,
            collapsed: shape == Group,
            kind: format!("Kind {id}"),
            data: id * 10,
            size,
            min_size: size,
            handles: Vec::new(),
        };
        if shape == Card {
            for ep in [input(id), output(id)] {
                node.handles.push(Handle {
                    role: ep.role,
                    key: ep.key,
                    socket: Socket(1),
                    single: ep.role == Role::Target,
                    offset: 0.5,
                });
            }
        }
        node
    }

    fn connection(from: u64, to: u64) -> Connection {
        Connection {
            source: output(from),
            target: input(to),
        }
    }

    fn edge(id: u64, from: u64, to: u64) -> Edge<u64> {
        Edge {
            id: EdgeId(id),
            connection: connection(from, to),
            data: id * 10,
        }
    }

    fn nested() -> Document {
        let mut outside = node(4, None, -300., Card);
        outside.handles[0].socket = Socket(2);
        Flow::try_new(
            vec![
                node(2, Some(20), 400., Card),
                node(10, None, 100., Group),
                node(3, Some(10), 700., Card),
                node(1, Some(20), 100., Card),
                node(20, Some(10), 40., Group),
                node(7, Some(10), 1000., Card),
                node(8, Some(10), 1200., Card),
                outside,
                node(5, None, 1700., Card),
                node(6, None, 1900., Card),
                node(9, None, 2200., Card),
            ],
            vec![
                edge(91, 4, 1),
                edge(92, 1, 2),
                edge(93, 2, 3),
                edge(94, 1, 5),
                edge(95, 1, 6),
                edge(96, 3, 8),
            ],
        )
        .unwrap()
    }

    fn request(view: &Document, edit: Edit) -> EditRequest {
        EditRequest {
            base: view.revision(),
            edit,
        }
    }

    #[test]
    fn root_coalesces_fanout_keeps_port_order_and_reuses_geometry_on_pan() {
        let source = nested();
        let mut projection = Projection::default();
        let mut state = FlowState::default();
        state.select_nodes(&source, [NodeId(10), NodeId(1), NodeId(9)]);
        projection.prepare(&source, None).unwrap();
        let view = projection.view(&source);
        state.reconcile(view);
        assert!(state.selected(NodeId(10)) && state.selected(NodeId(9)));
        assert!(!state.selected(NodeId(1)));
        state.press(&source, Press::Edge(EdgeId(92)), Vec2::ZERO);
        state.reconcile(view);
        assert_eq!(state.selected_edge(), None);
        let group = view.node(NodeId(10)).unwrap();
        assert_eq!(group.shape, Card);
        assert!(!group.collapsed);
        assert_eq!((group.kind.as_str(), group.data), ("Kind 10", 100));
        assert_eq!(group.size, Vec2::new(280., 252.));
        assert!(view.node(NodeId(20)).is_none());
        assert_eq!(projection.project_node(NodeId(1)), Some(group.id));
        assert_eq!(projection.project_endpoint(input(2)), None);
        let ports = projection.ports(group.id);
        assert_eq!(
            ports.iter().map(|p| p.leaf).collect::<Vec<_>>(),
            [
                output(2),
                output(3),
                input(1),
                output(1),
                input(7),
                output(7),
                output(8)
            ]
        );
        for port in ports {
            assert_eq!(projection.resolve(port.proxy), port.leaf);
            assert_eq!(projection.project_endpoint(port.leaf), Some(port.proxy));
            let handle = view.handle(port.proxy).unwrap();
            assert_eq!(handle.socket, Socket(1));
            assert_eq!(handle.single, port.leaf.role == Role::Target);
        }
        let out = projection.project_endpoint(output(1)).unwrap();
        assert_eq!(view.degree(out), 2);
        assert_eq!(state.world_anchor(view, out), Some(Vec2::new(380., 160.)));
        assert_eq!(
            view.edges().iter().map(|e| e.id.0).collect::<Vec<_>>(),
            [91, 94, 95]
        );
        assert_eq!(view.edges()[1].connection.source, out);
        assert_eq!(view.edges()[2].connection.source, out);
        assert_eq!(view.edges()[1].data, 940);
        let mut scene = Scene::default();
        assert!(scene.prepare(view, Route::Bezier));
        state.pan_by(Vec2::new(-140., 20.));
        projection.prepare(&source, None).unwrap();
        assert!(!scene.prepare(projection.view(&source), Route::Bezier));
        projection.prepare(&source, Some(NodeId(10))).unwrap();
        assert!(scene.prepare(projection.view(&source), Route::Bezier));
    }

    #[test]
    fn drill_down_strips_only_the_scope_transform_and_preserves_nested_frames() {
        let mut source = nested();
        let mut projection = Projection::default();
        let mut state = FlowState::default();
        let outer = NodeId(10);
        let inner = NodeId(20);
        projection.prepare(&source, Some(outer)).unwrap();
        let view = projection.view(&source);
        assert_eq!(projection.project_node(outer), None);
        assert_eq!(projection.project_node(NodeId(4)), None);
        assert_eq!(projection.project_node(NodeId(1)), Some(inner));
        assert_eq!(
            view.nodes().iter().map(|n| n.id.0).collect::<Vec<_>>(),
            [3, 20, 7, 8]
        );
        assert_eq!(
            view.edges().iter().map(|e| e.id.0).collect::<Vec<_>>(),
            [93, 96]
        );
        let card = view.node(inner).unwrap();
        assert_eq!(card.parent, None);
        assert_eq!(card.position, Vec2::new(140., 40.));
        let resize = Edit::Resize {
            node: inner,
            size: Vec2::new(1700., 900.),
        };
        assert_eq!(
            projection.translate(&source, request(view, resize)),
            Err(FlowError::InvalidGeometry(inner))
        );
        let start = card.position;
        state.press(view, Press::Header(inner), start);
        let moved = state.release(view, start + Vec2::new(30., -5.)).unwrap();
        let accepted = projection.translate(&source, moved.clone()).unwrap();
        source.apply(accepted, None).unwrap();
        assert_eq!(source.node(inner).unwrap().position, Vec2::new(70., 15.));
        assert_eq!(source.world_position(NodeId(1)), Some(Vec2::new(270., 55.)));
        assert_eq!(source.node(inner).unwrap().size, Vec2::new(1400., 400.));
        assert!(std::ptr::eq(projection.view(&source), &source));
        assert_eq!(
            projection.translate(&source, moved),
            Err(FlowError::StaleRevision)
        );

        projection.prepare(&source, Some(inner)).unwrap();
        let view = projection.view(&source);
        assert_eq!(view.edges()[0].id, EdgeId(92));
        assert_eq!(view.node(NodeId(1)).unwrap().position, Vec2::new(270., 55.));
        let delayed = request(view, Edit::Delete(vec![NodeId(1)]));
        projection.prepare(&source, Some(outer)).unwrap();
        assert_eq!(
            projection.translate(&source, delayed),
            Err(FlowError::StaleRevision)
        );
        let toggle = Edit::Collapse {
            node: inner,
            collapsed: true,
        };
        let req = request(projection.view(&source), toggle);
        source
            .apply(projection.translate(&source, req).unwrap(), None)
            .unwrap();
        projection.prepare(&source, Some(outer)).unwrap();
        let view = projection.view(&source);
        let frame = view.node(inner).unwrap();
        assert_eq!(frame.shape, Group);
        assert_eq!(frame.size, Vec2::new(1400., 400.));
        assert_eq!(view.node(NodeId(1)).unwrap().parent, Some(inner));
        assert_eq!(
            view.world_position(NodeId(1)),
            source.world_position(NodeId(1))
        );
        let edit = Edit::Move(vec![(NodeId(1), Vec2::new(110., 22.))]);
        let req = projection.translate(&source, request(view, edit)).unwrap();
        source.apply(req, None).unwrap();
        assert_eq!(source.world_position(NodeId(1)), Some(Vec2::new(280., 57.)));
        assert!(source.node(outer).unwrap().collapsed);
    }

    #[test]
    fn outside_drags_commit_only_leaf_connections_and_serialize_the_real_group() {
        let mut source = nested();
        let mut projection = Projection::default();
        let mut history = History::new(8);
        let mut state = FlowState::default();
        projection.prepare(&source, None).unwrap();
        let view = projection.view(&source);
        let out = projection.project_endpoint(output(2)).unwrap();
        let start = state.anchor(view, out).unwrap();
        state.press(view, Press::Handle(out), start);
        assert!(!state.can_drop(view, input(4)));
        let bad = state.anchor(view, input(4)).unwrap();
        assert_eq!(state.release(view, bad), None);
        let incompatible = Connection {
            source: out,
            target: input(4),
        };
        assert_eq!(
            projection.translate(&source, request(view, Edit::Connect(incompatible))),
            Err(FlowError::IncompatibleSockets(incompatible))
        );
        state.press(view, Press::Handle(out), start);
        let target = state.anchor(view, input(9)).unwrap();
        let connect = state.release(view, target).unwrap();
        let req = projection.translate(&source, connect).unwrap();
        let id = EdgeId(97);
        history.apply(&mut source, req, Some((id, 970))).unwrap();
        assert_eq!(source.edge(id).unwrap().connection, connection(2, 9));

        projection.prepare(&source, None).unwrap();
        let view = projection.view(&source);
        state.press(view, Press::Edge(id), start);
        state.press(view, Press::Handle(out), start);
        let other = projection.project_endpoint(output(1)).unwrap();
        let end = state.anchor(view, other).unwrap();
        let reconnect = state.release(view, end).unwrap();
        let req = projection.translate(&source, reconnect).unwrap();
        history.apply(&mut source, req, None).unwrap();
        assert_eq!(source.edge(id).unwrap().connection, connection(1, 9));
        assert!(history.undo(&mut source));
        assert_eq!(source.edge(id).unwrap().connection, connection(2, 9));
        assert!(history.redo(&mut source));

        let all = source.nodes().iter().map(|n| n.id).collect();
        let fragment = Fragment::from_selection(&source, &all).unwrap();
        let json = fragment
            .to_document_json(Viewport {
                zoom: 1.,
                translation: Vec2::ZERO,
                route: Route::Bezier,
            })
            .unwrap();
        let (loaded, _) = Fragment::<u64, u64>::from_document_json(&json).unwrap();
        let restored = Flow::try_new(loaded.nodes, loaded.edges).unwrap();
        let group = restored.node(NodeId(10)).unwrap();
        assert!(group.collapsed && group.handles.is_empty() && group.shape == Group);
        assert_eq!(restored.edge(id).unwrap().connection, connection(1, 9));
        assert_eq!(restored.edge(id).unwrap().data, 970);
        assert_eq!(
            restored.subflow(group.id).unwrap().outputs,
            [EdgeId(94), EdgeId(95), id]
        );
    }

    #[test]
    fn conversions_resolve_compact_ends_and_recover_the_hidden_input_wire() {
        let mut source = nested();
        let mut producer = node(11, Some(10), 500., Card);
        producer.handles[1].socket = Socket(2);
        source.insert(source.revision(), producer, None).unwrap();
        let mut projection = Projection::default();
        let mut state = FlowState::default();
        state.set_conversion_policy(|_, _| true);
        projection.prepare(&source, None).unwrap();
        let view = projection.view(&source);
        let out = projection.project_endpoint(output(1)).unwrap();
        let end = state.anchor(view, input(4)).unwrap();
        for (from, edge) in [(out, None), (input(5), Some(EdgeId(94)))] {
            state.press(view, Press::Handle(from), state.anchor(view, from).unwrap());
            let proposal = state.release(view, end).unwrap();
            assert_eq!(
                projection.translate(&source, proposal).unwrap(),
                request(
                    &source,
                    Edit::Convert {
                        connection: connection(1, 4),
                        edge
                    }
                )
            );
        }

        projection.prepare(&source, Some(NodeId(10))).unwrap();
        let view = projection.view(&source);
        let target = projection.project_endpoint(input(1)).unwrap();
        let end = state.anchor(view, target).unwrap();
        let start = state.anchor(view, output(11)).unwrap();
        state.press(view, Press::Handle(output(11)), start);
        assert_eq!(state.release(view, end + Vec2::new(80., 0.)), None);
        state.press(view, Press::Fresh(target), end);
        let proposal = state.release(view, start).unwrap();
        assert!(matches!(proposal.edit, Edit::Convert { edge: None, .. }));
        assert_eq!(
            projection.translate(&source, proposal.clone()).unwrap(),
            request(
                &source,
                Edit::Convert {
                    connection: connection(11, 1),
                    edge: Some(EdgeId(91))
                }
            )
        );
        projection.prepare(&source, None).unwrap();
        assert_eq!(
            projection.translate(&source, proposal),
            Err(FlowError::StaleRevision)
        );
    }

    #[test]
    fn scoped_external_input_replaces_only_on_explicit_fresh_drop_or_reverse_picker() {
        let mut source = nested();
        let mut projection = Projection::default();
        let mut state = FlowState::default();
        let scope = Some(NodeId(10));
        projection.prepare(&source, scope).unwrap();
        let view = projection.view(&source);
        let target = projection.project_endpoint(input(1)).unwrap();
        let end = state.anchor(view, target).unwrap();
        assert!(view.edge(EdgeId(91)).is_none());
        let start = state.anchor(view, output(3)).unwrap();
        state.press(view, Press::Handle(output(3)), start);
        assert!(state.can_drop(view, target));
        assert_eq!(state.release(view, end + Vec2::new(80., 0.)), None);
        let occupied = state.anchor(view, input(8)).unwrap();
        state.press(view, Press::Handle(input(8)), occupied);
        assert!(!state.can_drop(view, target));
        assert_eq!(state.release(view, end), None);

        state.press(view, Press::Fresh(target), end);
        let blank = Vec2::new(600., 600.);
        let picker = state.release(view, blank).unwrap();
        let req = projection.translate(&source, picker).unwrap();
        let Edit::InsertAt {
            position,
            wire:
                Some(Wire {
                    fixed,
                    edge: Some(edge),
                }),
        } = req.edit
        else {
            panic!("the picker must retain the external input wire");
        };
        assert_eq!((position, fixed, edge), (blank, input(1), EdgeId(91)));
        let mut history = History::new(4);
        let attachment = Attachment::Reconnect {
            edge,
            connection: Connection {
                source: output(11),
                target: fixed,
            },
        };
        history
            .insert(
                &mut source,
                req.base,
                node(11, Some(10), 500., Card),
                Some(attachment),
            )
            .unwrap();
        assert_eq!(source.edge(edge).unwrap().connection, connection(11, 1));
        assert!(history.undo(&mut source));
        assert_eq!(source.edge(edge).unwrap().connection, connection(4, 1));

        projection.prepare(&source, scope).unwrap();
        let view = projection.view(&source);
        state.press(view, Press::Fresh(target), end);
        let drop = state.release(view, start).unwrap();
        let req = projection.translate(&source, drop).unwrap();
        assert_eq!(
            req.edit,
            Edit::Reconnect {
                edge,
                connection: connection(3, 1)
            }
        );
        history.apply(&mut source, req, None).unwrap();
        assert_eq!(source.edge(edge).unwrap().data, 910);
        assert_eq!(source.edge(edge).unwrap().connection, connection(3, 1));
        assert_eq!(
            source.edge(EdgeId(96)).unwrap().connection,
            connection(3, 8)
        );
    }

    #[test]
    fn an_import_to_a_many_wire_input_survives_even_with_an_internal_producer() {
        let mut sink = node(1, Some(10), 300., Card);
        sink.handles[0].single = false;
        let source = Flow::try_new(
            vec![
                node(10, None, 100., Group),
                node(20, None, 500., Group),
                sink,
                node(2, Some(10), 100., Card),
                node(3, Some(20), 100., Card),
            ],
            vec![edge(1, 2, 1), edge(2, 3, 1)],
        )
        .unwrap();
        let mut projection = Projection::default();
        projection.prepare(&source, None).unwrap();
        let view = projection.view(&source);
        assert!(view.edge(EdgeId(1)).is_none());
        let c = view.edge(EdgeId(2)).unwrap().connection;
        assert_eq!((c.source.node, c.target.node), (NodeId(20), NodeId(10)));
        assert!(!view.handle(c.target).unwrap().single);
        assert_eq!(projection.resolve(c.source), output(3));
        assert_eq!(projection.resolve(c.target), input(1));
    }

    #[test]
    fn empty_composites_are_enterable_and_unfolded_root_borrows_the_document() {
        let mut source = Document::try_new(
            vec![node(10, None, 100., Group), node(4, None, -300., Card)],
            vec![],
        )
        .unwrap();
        let mut projection = Projection::default();
        let group = NodeId(10);
        projection.prepare(&source, None).unwrap();
        assert!(projection.is_composite(group));
        assert!(projection.ports(group).is_empty());
        let compact = projection.view(&source).node(group).unwrap();
        assert_eq!(compact.size, Vec2::new(280., 92.));
        assert!(compact.handles.is_empty());
        projection.prepare(&source, Some(group)).unwrap();
        assert!(projection.view(&source).nodes().is_empty());
        assert_eq!(
            projection.prepare(&source, Some(NodeId(4))),
            Err(FlowError::InvalidStructure)
        );
        assert_eq!(
            projection.prepare(&source, Some(NodeId(99))),
            Err(FlowError::MissingNode(NodeId(99)))
        );
        let command = request(
            &source,
            Edit::Collapse {
                node: group,
                collapsed: false,
            },
        );
        let req = projection.translate(&source, command).unwrap();
        source.apply(req, None).unwrap();
        projection.prepare(&source, None).unwrap();
        assert!(std::ptr::eq(projection.view(&source), &source));
        assert!(!projection.is_composite(group));
        assert_eq!(projection.project_endpoint(output(4)), Some(output(4)));
    }
}
