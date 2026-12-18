use std::{
    collections::{HashMap, HashSet},
    sync::atomic::{AtomicU64, Ordering},
};

use crate::{
    Attachment, Connection, Edge, EdgeId, Edit, EditRequest, Endpoint, HANDLE_RADIUS,
    HEADER_HEIGHT, Handle, MiniMap, Node, NodeId, Press, Preview, Rect, Revision, Role, Socket,
    Vec2, Wire, fit_transform,
};

pub(crate) const MIN_ZOOM: f32 = 0.5;
pub(crate) const MAX_ZOOM: f32 = 2.;

impl Revision {
    // Replacing a document must invalidate requests even when all IDs are reused.
    fn fresh() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(
            NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
                .expect("flow revision space exhausted"),
        )
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum FlowError {
    DuplicateNode(NodeId),
    DuplicateHandle(Endpoint),
    DuplicateEdge(EdgeId),
    DuplicateConnection(Connection),
    MissingNode(NodeId),
    MissingHandle(Endpoint),
    MissingEdge(EdgeId),
    ParentCycle(NodeId),
    EmptyBatch,
    NestedMove(NodeId),
    InvalidGeometry(NodeId),
    InvalidOffset(Endpoint),
    WrongDirection(Connection),
    SameNode(Connection),
    IncompatibleSockets(Connection),
    OccupiedInput(Endpoint),
    InvalidReconnect(EdgeId),
    InvalidAttachment(NodeId),
    HostOnlyEdit,
    InvalidStructure,
    EdgeDataMismatch,
    StaleRevision,
}

pub(crate) fn finite(p: Vec2) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

pub(crate) fn endpoint(node: NodeId, handle: &Handle) -> Endpoint {
    Endpoint {
        node,
        role: handle.role,
        key: handle.key,
    }
}

#[derive(Debug)]
struct Location {
    index: usize,
    world: Vec2,
    folded_height: f32,
}

#[derive(Debug)]
struct PortIndex {
    slot: usize,
    degree: usize,
    folded_offset: f32,
}

impl PortIndex {
    fn center<N>(&self, node: &Node<N>, size: Vec2) -> Vec2 {
        let handle = &node.handles[self.slot];
        let x = if handle.role == Role::Source {
            size.x
        } else {
            0.
        };
        let offset = if node.collapsed {
            self.folded_offset
        } else {
            handle.offset
        };
        Vec2::new(x, size.y * offset)
    }
}

#[derive(Debug)]
pub struct Flow<N, E> {
    document: Revision,
    revision: Revision,
    nodes: Vec<Node<N>>,
    edges: Vec<Edge<E>>,
    node_index: HashMap<NodeId, Location>,
    parents_first: Vec<NodeId>,
    handle_index: HashMap<Endpoint, PortIndex>,
    edge_index: HashMap<EdgeId, usize>,
    connections: HashSet<(Endpoint, Endpoint)>,
    // A scoped view reserves an occupied input with None when its producer is offstage.
    single_inputs: HashMap<Endpoint, Option<EdgeId>>,
}

impl<N, E> Flow<N, E> {
    pub fn try_new(nodes: Vec<Node<N>>, edges: Vec<Edge<E>>) -> Result<Self, FlowError> {
        let document = Revision::fresh();
        let mut flow = Self {
            document,
            revision: document,
            parents_first: Vec::with_capacity(nodes.len()),
            node_index: HashMap::with_capacity(nodes.len()),
            handle_index: HashMap::new(),
            edge_index: HashMap::with_capacity(edges.len()),
            connections: HashSet::with_capacity(edges.len()),
            single_inputs: HashMap::new(),
            nodes,
            edges,
        };
        for i in 0..flow.nodes.len() {
            flow.index_node(i, Vec2::ZERO)?;
        }
        flow.resolve_parents()?;
        for i in 0..flow.edges.len() {
            let edge = &flow.edges[i];
            flow.register_edge(edge.id, edge.connection)?;
        }
        Ok(flow)
    }

    fn index_node(&mut self, index: usize, world: Vec2) -> Result<(), FlowError> {
        let node = &self.nodes[index];
        // Handle order is immutable. Index the folded rows once so projecting a
        // socket never scans its siblings, even on a card with many wires.
        let sources = node
            .handles
            .iter()
            .filter(|h| h.role == Role::Source)
            .count();
        let targets = node.handles.len() - sources;
        let location = Location {
            index,
            world,
            folded_height: HEADER_HEIGHT * sources.max(targets).max(1) as f32,
        };
        if self.node_index.insert(node.id, location).is_some() {
            return Err(FlowError::DuplicateNode(node.id));
        }
        if !finite(node.min_size)
            || node.min_size.x <= 0.
            || node.min_size.y <= 0.
            || node.size.x < node.min_size.x
            || node.size.y < node.min_size.y
            || !finite(node.position + node.size)
        {
            return Err(FlowError::InvalidGeometry(node.id));
        }
        match node.shape {
            crate::NodeShape::Group if !node.handles.is_empty() => {
                return Err(FlowError::InvalidStructure);
            }
            crate::NodeShape::Reroute => {
                let [a, b] = node.handles.as_slice() else {
                    return Err(FlowError::InvalidStructure);
                };
                if node.collapsed
                    || a.role == b.role
                    || a.socket != b.socket
                    || [a, b].iter().any(|h| {
                        h.key != 0 || h.offset != 0.5 || (h.role == Role::Target && !h.single)
                    })
                {
                    return Err(FlowError::InvalidStructure);
                }
            }
            _ => {}
        }
        let (mut source, mut target) = (0usize, 0usize);
        for (slot, handle) in node.handles.iter().enumerate() {
            let ep = endpoint(node.id, handle);
            if !(0.0..=1.0).contains(&handle.offset) {
                return Err(FlowError::InvalidOffset(ep));
            }
            let (ordinal, count) = match handle.role {
                Role::Source => (&mut source, sources),
                Role::Target => (&mut target, targets),
            };
            let port = PortIndex {
                slot,
                degree: 0,
                folded_offset: (*ordinal as f32 + 0.5) / count as f32,
            };
            *ordinal += 1;
            if self.handle_index.insert(ep, port).is_some() {
                return Err(FlowError::DuplicateHandle(ep));
            }
        }
        Ok(())
    }

    // Unwind each new chain parent first, without recursion or changing paint order.
    fn resolve_parents(&mut self) -> Result<(), FlowError> {
        #[derive(Clone, Copy)]
        enum Visit {
            New,
            Visiting,
            Done,
        }
        let mut visits = vec![Visit::New; self.nodes.len()];
        for node in &self.nodes {
            let start = self.parents_first.len();
            let mut next = Some(node.id);
            while let Some(id) = next {
                let i = self.location(id)?.index;
                match visits[i] {
                    Visit::Done => break,
                    Visit::Visiting => return Err(FlowError::ParentCycle(id)),
                    Visit::New => visits[i] = Visit::Visiting,
                }
                self.parents_first.push(id);
                next = self.nodes[i].parent;
            }
            self.parents_first[start..].reverse();
            for &id in &self.parents_first[start..] {
                let i = self.node_index[&id].index;
                let node = &self.nodes[i];
                let world = self.parent_world(node) + node.position;
                if !finite(world + node.size) {
                    return Err(FlowError::InvalidGeometry(id));
                }
                self.node_index.get_mut(&id).unwrap().world = world;
                visits[i] = Visit::Done;
            }
        }
        Ok(())
    }

    fn location(&self, id: NodeId) -> Result<&Location, FlowError> {
        self.node_index.get(&id).ok_or(FlowError::MissingNode(id))
    }

    fn parent_world(&self, node: &Node<N>) -> Vec2 {
        node.parent
            .map_or(Vec2::ZERO, |parent| self.node_index[&parent].world)
    }

    pub fn nodes(&self) -> &[Node<N>] {
        &self.nodes
    }

    pub fn edges(&self) -> &[Edge<E>] {
        &self.edges
    }

    /// Accepted position, independent of any view's drag preview.
    pub fn world_position(&self, id: NodeId) -> Option<Vec2> {
        self.node_index.get(&id).map(|location| location.world)
    }

    pub(crate) fn parents_first(&self) -> &[NodeId] {
        &self.parents_first
    }

    pub fn revision(&self) -> Revision {
        self.revision
    }

    // A projection is a different revision, but its selections name the same objects.
    pub(crate) fn inherit_document(&mut self, source: &Self) {
        self.document = source.document;
    }

    pub fn handle(&self, ep: Endpoint) -> Option<&Handle> {
        let index = self.handle_index.get(&ep)?;
        Some(&self.nodes[self.node_index[&ep.node].index].handles[index.slot])
    }

    pub fn node(&self, id: NodeId) -> Option<&Node<N>> {
        self.node_index.get(&id).map(|loc| &self.nodes[loc.index])
    }

    /// The visible wire occupying a single-input socket, if any.
    pub fn incoming_single(&self, input: Endpoint) -> Option<&Edge<E>> {
        self.edge(self.input_edge(input)?)
    }

    fn input_edge(&self, input: Endpoint) -> Option<EdgeId> {
        self.single_inputs.get(&input).copied().flatten()
    }

    pub(crate) fn reserve_external_input(&mut self, input: Endpoint) {
        self.single_inputs.insert(input, None);
    }

    pub fn edge(&self, id: EdgeId) -> Option<&Edge<E>> {
        self.edge_index.get(&id).map(|&i| &self.edges[i])
    }

    pub fn degree(&self, endpoint: Endpoint) -> usize {
        self.handle_index
            .get(&endpoint)
            .map_or(0, |port| port.degree)
    }

    pub(crate) fn into_parts(self) -> (Vec<Node<N>>, Vec<Edge<E>>) {
        (self.nodes, self.edges)
    }

    pub(crate) fn validate_connection(
        &self,
        c: Connection,
        edge: Option<EdgeId>,
    ) -> Result<(), FlowError> {
        if self.required_conversion(c, edge)?.is_some() {
            return Err(FlowError::IncompatibleSockets(c));
        }
        Ok(())
    }

    /// Check every wire constraint before distinguishing direct from convertible drops.
    pub(crate) fn required_conversion(
        &self,
        c: Connection,
        edge: Option<EdgeId>,
    ) -> Result<Option<(Socket, Socket)>, FlowError> {
        if c.source.role != Role::Source || c.target.role != Role::Target {
            return Err(FlowError::WrongDirection(c));
        }
        if c.source.node == c.target.node {
            return Err(FlowError::SameNode(c));
        }
        let source = self
            .handle(c.source)
            .ok_or(FlowError::MissingHandle(c.source))?;
        let target = self
            .handle(c.target)
            .ok_or(FlowError::MissingHandle(c.target))?;
        if self.connections.contains(&(c.source, c.target)) {
            return Err(FlowError::DuplicateConnection(c));
        }
        if let Some(id) = edge {
            let &i = self.edge_index.get(&id).ok_or(FlowError::MissingEdge(id))?;
            let old = self.edges[i].connection;
            if old.source != c.source && old.target != c.target {
                return Err(FlowError::InvalidReconnect(id));
            }
        }
        // Only a fresh drag can replace an external input. The projection restores
        // the original wire ID when translating the request to the document.
        if let Some(&id) = self.single_inputs.get(&c.target)
            && id != edge
        {
            return Err(FlowError::OccupiedInput(c.target));
        }
        Ok((!source.socket.accepts(target.socket)).then_some((source.socket, target.socket)))
    }

    fn index_connection(&mut self, id: EdgeId, c: Connection) {
        self.connections.insert((c.source, c.target));
        for ep in [c.source, c.target] {
            self.handle_index.get_mut(&ep).unwrap().degree += 1;
        }
        if self.handle(c.target).unwrap().single {
            self.single_inputs.insert(c.target, Some(id));
        }
    }

    fn register_edge(&mut self, id: EdgeId, c: Connection) -> Result<(), FlowError> {
        self.validate_connection(c, None)?;
        if self.edge_index.contains_key(&id) {
            return Err(FlowError::DuplicateEdge(id));
        }
        self.edge_index.insert(id, self.edge_index.len());
        self.index_connection(id, c);
        Ok(())
    }

    fn attach(&mut self, attachment: Attachment<E>) -> Result<(), FlowError> {
        match attachment {
            Attachment::New(edge) => {
                self.register_edge(edge.id, edge.connection)?;
                self.edges.push(edge);
            }
            Attachment::Reconnect { edge, connection } => {
                self.validate_connection(connection, Some(edge))?;
                let i = self.edge_index[&edge];
                let old = self.edges[i].connection;
                self.connections.remove(&(old.source, old.target));
                self.single_inputs.remove(&old.target);
                for ep in [old.source, old.target] {
                    self.handle_index.get_mut(&ep).unwrap().degree -= 1;
                }
                self.edges[i].connection = connection;
                self.index_connection(edge, connection);
            }
        }
        Ok(())
    }

    /// Commit a picker choice and its optional wire as one graph revision.
    pub fn insert(
        &mut self,
        base: Revision,
        node: Node<N>,
        attachment: Option<Attachment<E>>,
    ) -> Result<(), FlowError> {
        if base != self.revision {
            return Err(FlowError::StaleRevision);
        }
        let id = node.id;
        if self.node_index.contains_key(&id) {
            return Err(FlowError::DuplicateNode(id));
        }
        let world = match node.parent {
            Some(parent) if parent == id => return Err(FlowError::ParentCycle(id)),
            Some(parent) => self.location(parent)?.world + node.position,
            None => node.position,
        };
        if !finite(world + node.size) {
            return Err(FlowError::InvalidGeometry(id));
        }
        if let Some(link) = &attachment {
            let c = match link {
                Attachment::New(edge) => edge.connection,
                Attachment::Reconnect { connection, .. } => *connection,
            };
            if c.source.node != id && c.target.node != id {
                return Err(FlowError::InvalidAttachment(id));
            }
        }

        // Stage only the new node so the ordinary connection checks see its sockets.
        // No existing edge or index changes until all checks have passed.
        let index = self.nodes.len();
        self.nodes.push(node);
        let result = self
            .index_node(index, world)
            .and_then(|_| match attachment {
                Some(link) => self.attach(link),
                None => Ok(()),
            });
        if let Err(error) = result {
            self.node_index.remove(&id);
            for handle in self.nodes.pop().unwrap().handles {
                self.handle_index.remove(&endpoint(id, &handle));
            }
            return Err(error);
        }
        self.parents_first.push(id);
        self.revision = Revision::fresh();
        Ok(())
    }

    fn move_nodes(&mut self, moves: Vec<(NodeId, Vec2)>) -> Result<(), FlowError> {
        if moves.is_empty() {
            return Err(FlowError::EmptyBatch);
        }
        let mut changed = HashMap::with_capacity(moves.len());
        for &(id, position) in &moves {
            let node = &self.nodes[self.location(id)?.index];
            if !finite(position + node.size) {
                return Err(FlowError::InvalidGeometry(id));
            }
            if changed.insert(id, position).is_some() {
                return Err(FlowError::DuplicateNode(id));
            }
        }

        // Replace the proposed local positions with resolved world positions, also
        // validating descendants before touching any accepted geometry.
        for &id in &self.parents_first {
            let node = &self.nodes[self.node_index[&id].index];
            let parent = node.parent.and_then(|p| changed.get(&p).copied());
            let world = match (changed.get(&id), parent) {
                (Some(_), Some(_)) => return Err(FlowError::NestedMove(id)),
                (Some(&position), None) => self.parent_world(node) + position,
                (None, Some(parent)) => parent + node.position,
                (None, None) => continue,
            };
            if !finite(world + node.size) {
                return Err(FlowError::InvalidGeometry(id));
            }
            changed.insert(id, world);
        }
        for (id, position) in moves {
            self.nodes[self.node_index[&id].index].position = position;
        }
        for (id, world) in changed {
            self.node_index.get_mut(&id).unwrap().world = world;
        }
        Ok(())
    }

    fn remove_edges(&mut self, remove: impl Fn(&Edge<E>) -> bool) {
        let mut index = 0;
        self.edges.retain(|edge| {
            if remove(edge) {
                let Connection { source, target } = edge.connection;
                self.edge_index.remove(&edge.id);
                self.connections.remove(&(source, target));
                self.single_inputs.remove(&target);
                for ep in [source, target] {
                    self.handle_index.get_mut(&ep).unwrap().degree -= 1;
                }
                return false;
            }
            *self.edge_index.get_mut(&edge.id).unwrap() = index;
            index += 1;
            true
        });
    }

    fn delete_nodes(&mut self, ids: Vec<NodeId>) -> Result<(), FlowError> {
        if ids.is_empty() {
            return Err(FlowError::EmptyBatch);
        }
        let mut removed = HashSet::with_capacity(ids.len());
        for id in ids {
            self.location(id)?;
            if !removed.insert(id) {
                return Err(FlowError::DuplicateNode(id));
            }
        }

        self.parents_first.retain(|id| {
            let node = &self.nodes[self.node_index[id].index];
            if node.parent.is_some_and(|parent| removed.contains(&parent)) {
                removed.insert(*id);
            }
            !removed.contains(id)
        });
        self.remove_edges(|edge| {
            let Connection { source, target } = edge.connection;
            removed.contains(&source.node) || removed.contains(&target.node)
        });
        self.handle_index
            .retain(|ep, _| !removed.contains(&ep.node));
        self.nodes.retain(|node| !removed.contains(&node.id));
        for id in removed {
            self.node_index.remove(&id);
        }
        for (i, node) in self.nodes.iter().enumerate() {
            self.node_index.get_mut(&node.id).unwrap().index = i;
        }
        Ok(())
    }

    /// Commit a host-approved request. Only `Connect` needs a fresh edge ID and data.
    pub fn apply(
        &mut self,
        request: EditRequest,
        new_edge: Option<(EdgeId, E)>,
    ) -> Result<(), FlowError> {
        if request.base != self.revision {
            return Err(FlowError::StaleRevision);
        }
        match (request.edit, new_edge) {
            (Edit::Move(moves), None) => self.move_nodes(moves)?,
            (Edit::Collapse { node, collapsed }, None) => {
                let i = self.location(node)?.index;
                if self.nodes[i].shape == crate::NodeShape::Reroute {
                    return Err(FlowError::InvalidStructure);
                }
                self.nodes[i].collapsed = collapsed;
            }
            (Edit::Resize { node, size }, None) => {
                let location = self.location(node)?;
                let i = location.index;
                let accepted = &self.nodes[i];
                if accepted.collapsed
                    || size.x < accepted.min_size.x
                    || size.y < accepted.min_size.y
                    || !finite(accepted.position + size)
                    || !finite(location.world + size)
                {
                    return Err(FlowError::InvalidGeometry(node));
                }
                self.nodes[i].size = size;
            }
            (Edit::Delete(ids), None) => self.delete_nodes(ids)?,
            (Edit::Disconnect(id), None) => {
                if !self.edge_index.contains_key(&id) {
                    return Err(FlowError::MissingEdge(id));
                }
                self.remove_edges(|edge| edge.id == id);
            }
            (Edit::Connect(connection), Some((id, data))) => {
                self.attach(Attachment::New(Edge {
                    id,
                    connection,
                    data,
                }))?;
            }
            (Edit::Reconnect { edge, connection }, None) => {
                self.attach(Attachment::Reconnect { edge, connection })?;
            }
            (Edit::InsertAt { .. } | Edit::Convert { .. }, _) => {
                return Err(FlowError::HostOnlyEdit);
            }
            _ => return Err(FlowError::EdgeDataMismatch),
        }
        self.revision = Revision::fresh();
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
enum Drag {
    Pan {
        press: Vec2,
    },
    Marquee {
        press: Vec2,
    },
    Minimap(MiniMap),
    Move {
        press: Vec2,
        world: Vec2,
        moving: bool,
    },
    Resize {
        node: NodeId,
        world: Vec2,
    },
    Connect {
        press: Vec2,
        wire: Wire,
        occluded: bool,
    },
}

#[derive(Clone, Copy, Debug)]
struct Gesture {
    base: Revision,
    local: Vec2,
    drag: Drag,
}

#[derive(Debug)]
pub struct FlowState {
    zoom: f32,
    min_zoom: f32,
    translation: Vec2,
    document: Option<Revision>,
    selection: HashSet<NodeId>,
    selected_edge: Option<EdgeId>,
    partial_marquee: bool,
    conversion_policy: fn(Socket, Socket) -> bool,
    gesture: Option<Gesture>,
}

impl Default for FlowState {
    fn default() -> Self {
        Self {
            zoom: 1.,
            min_zoom: MIN_ZOOM,
            translation: Vec2::ZERO,
            document: None,
            selection: HashSet::new(),
            selected_edge: None,
            partial_marquee: false,
            conversion_policy: |_, _| false,
            gesture: None,
        }
    }
}

impl FlowState {
    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    pub fn screen(&self, world: Vec2) -> Vec2 {
        world * self.zoom + self.translation
    }

    pub fn world(&self, local: Vec2) -> Vec2 {
        (local - self.translation) * self.zoom.recip()
    }

    /// Set the lower bound for interactive zoom and fit on this camera (12.5–200%).
    /// Raising it keeps the pane origin fixed. Version 1 file viewports still require 50–200%.
    pub fn set_min_zoom(&mut self, zoom: f32) {
        if zoom.is_finite() {
            self.min_zoom = zoom.clamp(0.125, MAX_ZOOM);
            self.zoom_at(Vec2::ZERO, self.zoom);
        }
    }

    pub fn zoom_at(&mut self, local: Vec2, zoom: f32) {
        let zoom = zoom.clamp(self.min_zoom, MAX_ZOOM);
        if zoom != self.zoom && !zoom.is_nan() && finite(local) {
            self.translation = local - self.world(local) * zoom;
            self.zoom = zoom;
        }
    }

    pub fn pan_by(&mut self, delta: Vec2) {
        self.translation += delta;
    }

    pub fn fit_view<N, E>(&mut self, flow: &Flow<N, E>, pane_size: Vec2, padding: f32) {
        let frame = Rect {
            min: Vec2::ZERO,
            max: pane_size,
        };
        if let Some(bounds) = self.bounds(flow)
            && let Some((zoom, translation)) =
                fit_transform(bounds, frame, padding, self.min_zoom, MAX_ZOOM)
        {
            self.zoom = zoom;
            self.translation = translation;
        }
    }

    pub fn selected(&self, id: NodeId) -> bool {
        self.selection.contains(&id)
    }

    pub fn selection(&self) -> &HashSet<NodeId> {
        &self.selection
    }

    pub fn selected_edge(&self) -> Option<EdgeId> {
        self.selected_edge
    }

    pub fn select_nodes<N, E>(&mut self, flow: &Flow<N, E>, ids: impl IntoIterator<Item = NodeId>) {
        self.cancel();
        self.clear_selection();
        self.document = Some(flow.document);
        self.selection.extend(
            ids.into_iter()
                .filter(|id| flow.node_index.contains_key(id)),
        );
    }

    pub fn clear_selection(&mut self) {
        self.selection.clear();
        self.selected_edge = None;
    }

    /// By default a marquee must fully enclose a node.
    pub fn set_partial_marquee(&mut self, partial: bool) {
        self.partial_marquee = partial;
    }

    /// Opt into `Edit::Convert` proposals for directed (source, target) socket pairs.
    /// Disabled by default. This never changes which wires the document accepts.
    pub fn set_conversion_policy(&mut self, policy: fn(Socket, Socket) -> bool) {
        self.conversion_policy = policy;
    }

    pub fn marquee(&self) -> Option<Rect> {
        let gesture = self.gesture?;
        match gesture.drag {
            Drag::Marquee { press } => Some(Rect::new(press, gesture.local)),
            _ => None,
        }
    }

    pub fn minimap_drag(&self) -> Option<MiniMap> {
        match self.gesture?.drag {
            Drag::Minimap(map) => Some(map),
            _ => None,
        }
    }

    /// Preserve surviving selections on an edit, never across document replacement.
    pub fn reconcile<N, E>(&mut self, flow: &Flow<N, E>) {
        if self.gesture.is_some_and(|g| g.base != flow.revision) {
            self.cancel();
        }
        if self.document != Some(flow.document) {
            self.document = Some(flow.document);
            self.clear_selection();
        } else {
            self.selection.retain(|id| flow.node_index.contains_key(id));
            self.selected_edge = self
                .selected_edge
                .filter(|id| flow.edge_index.contains_key(id));
        }
    }

    pub fn delete_selection<N, E>(&self, flow: &Flow<N, E>) -> Option<EditRequest> {
        if self.active() || self.document != Some(flow.document) {
            return None;
        }
        if let Some(id) = self.selected_edge {
            return flow.edge_index.contains_key(&id).then_some(EditRequest {
                base: flow.revision,
                edit: Edit::Disconnect(id),
            });
        }
        if self.selection.is_empty() {
            return None;
        }
        let ids: Vec<_> = flow
            .nodes()
            .iter()
            .filter(|node| self.selected(node.id))
            .map(|node| node.id)
            .collect();
        (!ids.is_empty()).then_some(EditRequest {
            base: flow.revision,
            edit: Edit::Delete(ids),
        })
    }

    fn selected_ancestor<N, E>(&self, flow: &Flow<N, E>, node: &Node<N>) -> bool {
        let mut parent = node.parent;
        while let Some(id) = parent {
            if self.selected(id) {
                return true;
            }
            parent = flow.nodes[flow.node_index[&id].index].parent;
        }
        false
    }

    /// Absolute world position, including the preview of any moving ancestor.
    pub fn position<N, E>(&self, flow: &Flow<N, E>, node: &Node<N>) -> Vec2 {
        let position = flow.node_index[&node.id].world;
        if let Some(Gesture {
            drag:
                Drag::Move {
                    world,
                    moving: true,
                    ..
                },
            local,
            base,
        }) = self.gesture
            && base == flow.revision
            && (self.selected(node.id) || self.selected_ancestor(flow, node))
        {
            return position + (self.world(local) - world);
        }
        position
    }

    /// Displayed frame in world units, including any pending resize.
    pub fn size<N, E>(&self, flow: &Flow<N, E>, node: &Node<N>) -> Vec2 {
        if node.collapsed && node.shape == crate::NodeShape::Card {
            let height = flow.node_index[&node.id].folded_height;
            return Vec2::new(node.size.x, height.min(node.size.y));
        }
        if let Some(Gesture {
            drag: Drag::Resize { node: id, world },
            local,
            base,
        }) = self.gesture
            && base == flow.revision
            && id == node.id
        {
            let size = node.size + (self.world(local) - world);
            return Vec2::new(size.x.max(node.min_size.x), size.y.max(node.min_size.y));
        }
        node.size
    }

    pub fn bounds<N, E>(&self, flow: &Flow<N, E>) -> Option<Rect> {
        flow.nodes()
            .iter()
            .map(|node| {
                let min = self.position(flow, node);
                Rect {
                    min,
                    max: min + self.size(flow, node),
                }
            })
            .reduce(Rect::union)
    }

    pub fn world_anchor<N, E>(&self, flow: &Flow<N, E>, ep: Endpoint) -> Option<Vec2> {
        let port = flow.handle_index.get(&ep)?;
        let node = &flow.nodes[flow.node_index[&ep.node].index];
        Some(self.position(flow, node) + port.center(node, self.size(flow, node)))
    }

    pub fn anchor<N, E>(&self, flow: &Flow<N, E>, ep: Endpoint) -> Option<Vec2> {
        self.world_anchor(flow, ep).map(|p| self.screen(p))
    }

    fn start_wire<N, E>(&self, flow: &Flow<N, E>, ep: Endpoint) -> Wire {
        // A selected edge disambiguates a shared source or a many-wire target.
        for id in [self.selected_edge, flow.input_edge(ep)]
            .into_iter()
            .flatten()
        {
            let Some(&i) = flow.edge_index.get(&id) else {
                continue;
            };
            let Connection { source, target } = flow.edges[i].connection;
            if source == ep || target == ep {
                return Wire {
                    fixed: if source == ep { target } else { source },
                    edge: Some(id),
                };
            }
        }
        Wire {
            fixed: ep,
            edge: None,
        }
    }

    fn active_wire<N, E>(&self, flow: &Flow<N, E>) -> Option<(Wire, Vec2)> {
        let Gesture {
            base,
            local,
            drag: Drag::Connect { wire, .. },
        } = self.gesture?
        else {
            return None;
        };
        (base == flow.revision).then_some((wire, local))
    }

    fn wire_edit<N, E>(&self, flow: &Flow<N, E>, wire: Wire, ep: Endpoint) -> Option<Edit> {
        let (source, target) = match wire.fixed.role {
            Role::Source => (wire.fixed, ep),
            Role::Target => (ep, wire.fixed),
        };
        let connection = Connection { source, target };
        // Only fresh drags may take over an occupied input, retaining its edge.
        let edge = wire.edge.or_else(|| flow.input_edge(target));
        if let Some((from, to)) = flow.required_conversion(connection, edge).ok()? {
            return (self.conversion_policy)(from, to)
                .then_some(Edit::Convert { connection, edge });
        }
        Some(match edge {
            Some(edge) => Edit::Reconnect { edge, connection },
            None => Edit::Connect(connection),
        })
    }

    /// Whether an explicit drop on this handle would propose a wire or conversion.
    pub fn can_drop<N, E>(&self, flow: &Flow<N, E>, ep: Endpoint) -> bool {
        self.active_wire(flow)
            .is_some_and(|(wire, _)| self.wire_edit(flow, wire, ep).is_some())
    }

    fn wire_drop<N, E>(
        &self,
        flow: &Flow<N, E>,
        wire: Wire,
        local: Vec2,
    ) -> (Option<Endpoint>, Option<Edit>) {
        // Direct hits win in paint order, even if invalid. Preserve the nearby
        // snap outside nodes, but never replace an occupied input by body drop.
        let position = self.world(local);
        let point = Rect {
            min: position,
            max: position,
        };
        let mut body = None;
        let mut nearest = None;
        let mut radius = HANDLE_RADIUS * 2.;
        for node in flow.nodes.iter().rev() {
            if node.shape == crate::NodeShape::Group {
                continue;
            }
            let min = self.position(flow, node);
            let size = self.size(flow, node);
            let frame = Rect {
                min,
                max: min + size,
            };
            for handle in node.handles.iter().rev() {
                let ep = endpoint(node.id, handle);
                let center = self.screen(min + flow.handle_index[&ep].center(node, size));
                let distance = (local - center).length();
                if distance <= HANDLE_RADIUS {
                    return (Some(ep), self.wire_edit(flow, wire, ep));
                }
                if distance < radius {
                    nearest = Some(ep);
                    radius = distance;
                }
            }
            // The frontmost body occludes the sockets of all cards behind it.
            if frame.contains(point) {
                body = Some(node);
                break;
            }
        }
        if let Some(node) = body {
            let mut conversion = None;
            for handle in &node.handles {
                let ep = endpoint(node.id, handle);
                if !flow.single_inputs.contains_key(&ep)
                    && let Some(edit) = self.wire_edit(flow, wire, ep)
                {
                    if !matches!(edit, Edit::Convert { .. }) {
                        return (Some(ep), Some(edit));
                    }
                    conversion.get_or_insert((ep, edit));
                }
            }
            return conversion.unzip();
        }
        if let Some(ep) = nearest {
            return (Some(ep), self.wire_edit(flow, wire, ep));
        }
        // A fresh reverse drag keeps the pressed input fixed. The picker must
        // replace its incoming wire just as a direct drop on an output would.
        let edge = wire.edge.or_else(|| flow.input_edge(wire.fixed));
        let edit = Edit::InsertAt {
            position,
            wire: Some(Wire { edge, ..wire }),
        };
        (None, finite(position).then_some(edit))
    }

    pub fn preview<N, E>(&self, flow: &Flow<N, E>) -> Option<Preview> {
        let (wire, local) = self.active_wire(flow)?;
        let fixed = self.anchor(flow, wire.fixed)?;
        let (candidate, edit) =
            if matches!(self.gesture?.drag, Drag::Connect { occluded: true, .. }) {
                (None, None)
            } else {
                self.wire_drop(flow, wire, local)
            };
        let other = candidate
            .and_then(|ep| self.anchor(flow, ep))
            .unwrap_or(local);
        let (start, end) = match wire.fixed.role {
            Role::Source => (fixed, other),
            Role::Target => (other, fixed),
        };
        Some(Preview {
            wire,
            start,
            end,
            candidate,
            valid: candidate.is_some() && edit.is_some(),
        })
    }

    pub fn active(&self) -> bool {
        self.gesture.is_some()
    }

    /// True only while the gesture can change the projected world geometry.
    pub fn geometry_preview(&self) -> bool {
        self.gesture.as_ref().is_some_and(|gesture| {
            matches!(
                gesture.drag,
                Drag::Move { moving: true, .. } | Drag::Resize { .. }
            )
        })
    }

    pub fn cancel(&mut self) {
        self.gesture = None;
    }

    pub fn press<N, E>(&mut self, flow: &Flow<N, E>, owner: Press, local: Vec2) {
        self.cancel();
        if !finite(local) {
            return;
        }
        if self.document != Some(flow.document) {
            self.reconcile(flow);
        }
        let drag = match owner {
            Press::Pane => Drag::Pan { press: local },
            Press::Marquee => Drag::Marquee { press: local },
            Press::Minimap(map) => {
                self.translation = map.pane_size * 0.5 - map.world(local) * self.zoom;
                Drag::Minimap(map)
            }
            Press::Edge(id) if flow.edge_index.contains_key(&id) => {
                self.clear_selection();
                self.selected_edge = Some(id);
                return;
            }
            Press::Toggle(node) if flow.node_index.contains_key(&node) => {
                self.selected_edge = None;
                if !self.selection.insert(node) {
                    self.selection.remove(&node);
                }
                return;
            }
            Press::Header(node) | Press::Resize(node) => {
                let Some(accepted) = flow.node(node) else {
                    return;
                };
                let resize = matches!(owner, Press::Resize(_));
                if resize && accepted.collapsed {
                    return;
                }
                if !self.selected(node) {
                    self.clear_selection();
                    self.selection.insert(node);
                }
                let world = self.world(local);
                if resize {
                    Drag::Resize { node, world }
                } else {
                    Drag::Move {
                        press: local,
                        world,
                        moving: false,
                    }
                }
            }
            Press::Handle(ep) | Press::Fresh(ep) if flow.handle_index.contains_key(&ep) => {
                let wire = if matches!(owner, Press::Fresh(_)) {
                    Wire {
                        fixed: ep,
                        edge: None,
                    }
                } else {
                    self.start_wire(flow, ep)
                };
                Drag::Connect {
                    press: local,
                    wire,
                    occluded: false,
                }
            }
            _ => return,
        };
        self.gesture = Some(Gesture {
            base: flow.revision,
            local,
            drag,
        });
    }

    pub fn drag<N, E>(&mut self, flow: &Flow<N, E>, local: Vec2) {
        self.drag_over(flow, local, false);
    }

    pub(crate) fn drag_over<N, E>(&mut self, flow: &Flow<N, E>, local: Vec2, over_overlay: bool) {
        let Some(gesture) = &mut self.gesture else {
            return;
        };
        if gesture.base != flow.revision {
            return self.reconcile(flow);
        }
        if !finite(local) {
            return self.cancel();
        }
        match &mut gesture.drag {
            Drag::Pan { .. } => self.translation += local - gesture.local,
            Drag::Minimap(map) => {
                self.translation = map.pane_size * 0.5 - map.world(local) * self.zoom;
            }
            Drag::Move { press, moving, .. } => *moving |= (local - *press).length() >= 2.,
            Drag::Connect { occluded, .. } => *occluded = over_overlay,
            Drag::Marquee { .. } | Drag::Resize { .. } => {}
        }
        gesture.local = local;
    }

    fn finish<N, E>(&mut self, flow: &Flow<N, E>) -> Option<EditRequest> {
        let gesture = self.gesture?;
        let edit = match gesture.drag {
            Drag::Pan { press } => {
                if gesture.local == press {
                    self.clear_selection();
                }
                return None;
            }
            Drag::Minimap(_) => return None,
            Drag::Marquee { .. } => {
                let rect = self.marquee()?;
                self.clear_selection();
                for node in flow.nodes() {
                    let min = self.screen(self.position(flow, node));
                    let frame = Rect {
                        min,
                        max: min + self.size(flow, node) * self.zoom,
                    };
                    let hit = if self.partial_marquee {
                        rect.intersects(frame)
                    } else {
                        rect.contains(frame)
                    };
                    if hit {
                        self.selection.insert(node.id);
                    }
                }
                return None;
            }
            Drag::Move { world, moving, .. } => {
                let delta = self.world(gesture.local) - world;
                if !moving || delta == Vec2::ZERO {
                    return None;
                }
                let moves: Vec<_> = flow
                    .nodes()
                    .iter()
                    .filter(|node| self.selected(node.id) && !self.selected_ancestor(flow, node))
                    .map(|node| (node.id, node.position + delta))
                    .collect();
                if moves.is_empty() {
                    return None;
                }
                Edit::Move(moves)
            }
            Drag::Resize { node, .. } => {
                let accepted = &flow.nodes[flow.node_index[&node].index];
                let size = self.size(flow, accepted);
                if size == accepted.size {
                    return None;
                }
                Edit::Resize { node, size }
            }
            Drag::Connect { press, wire, .. } => {
                if (gesture.local - press).length() < 2. {
                    return None;
                }
                self.wire_drop(flow, wire, gesture.local).1?
            }
        };
        Some(EditRequest {
            base: gesture.base,
            edit,
        })
    }

    /// Use the actual release point even if the last move event was coalesced.
    pub fn release<N, E>(&mut self, flow: &Flow<N, E>, local: Vec2) -> Option<EditRequest> {
        self.drag(flow, local);
        let request = self.finish(flow);
        self.cancel();
        request
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const YES: Endpoint = Endpoint {
        node: NodeId(1),
        role: Role::Source,
        key: 1,
    };
    const NO: Endpoint = Endpoint { key: 2, ..YES };
    const INPUT: Endpoint = Endpoint {
        node: NodeId(2),
        role: Role::Target,
        key: 1,
    };

    fn node(id: NodeId, parent: Option<NodeId>, position: Vec2) -> Node<()> {
        Node {
            shape: crate::NodeShape::Card,
            collapsed: false,
            id,
            kind: "test".into(),
            parent,
            min_size: Vec2::new(40., 30.),
            position,
            size: Vec2::new(100., 100.),
            handles: Vec::new(),
            data: (),
        }
    }

    fn handle(ep: Endpoint, offset: f32) -> Handle {
        Handle {
            socket: Socket(0),
            single: false,
            role: ep.role,
            key: ep.key,
            offset,
        }
    }

    fn branch() -> Flow<(), ()> {
        let nodes = vec![
            Node {
                handles: vec![handle(YES, 0.25), handle(NO, 0.75)],
                ..node(YES.node, None, Vec2::new(-10., 20.))
            },
            Node {
                handles: vec![handle(INPUT, 0.5)],
                ..node(INPUT.node, None, Vec2::new(300., 20.))
            },
        ];
        let edge = Edge {
            id: EdgeId(1),
            connection: Connection {
                source: YES,
                target: INPUT,
            },
            data: (),
        };
        Flow::try_new(nodes, vec![edge]).unwrap()
    }

    #[test]
    fn folding_preserves_expanded_geometry_and_invalidates_a_pending_resize() {
        let mut card = node(YES.node, None, Vec2::ZERO);
        let expanded = Vec2::new(180., 240.);
        card.size = expanded;
        card.handles = vec![handle(NO, 0.75), handle(SAME, 0.25), handle(YES, 0.5)];
        let mut flow = Flow::<_, ()>::try_new(vec![card], vec![]).unwrap();
        let mut history = crate::History::new(2);
        let mut view = FlowState::default();
        view.press(&flow, Press::Resize(YES.node), expanded);
        let end = expanded + Vec2::new(20., 30.);
        view.drag(&flow, end);
        let fold = EditRequest {
            base: flow.revision(),
            edit: Edit::Collapse {
                node: YES.node,
                collapsed: true,
            },
        };
        history.apply(&mut flow, fold.clone(), None).unwrap();
        assert_eq!(view.release(&flow, end), None);
        assert_eq!(flow.apply(fold, None), Err(FlowError::StaleRevision));
        assert_eq!(flow.nodes()[0].size, expanded);
        assert_eq!(view.size(&flow, &flow.nodes()[0]), Vec2::new(180., 80.));
        assert_eq!(view.world_anchor(&flow, NO), Some(Vec2::new(180., 20.)));
        assert_eq!(view.world_anchor(&flow, SAME), Some(Vec2::new(0., 40.)));
        assert_eq!(view.world_anchor(&flow, YES), Some(Vec2::new(180., 60.)));

        view.press(&flow, Press::Resize(YES.node), expanded);
        assert!(!view.active());
        let resize = EditRequest {
            base: flow.revision(),
            edit: Edit::Resize {
                node: YES.node,
                size: end,
            },
        };
        assert_eq!(
            flow.apply(resize, None),
            Err(FlowError::InvalidGeometry(YES.node))
        );
        assert!(history.undo(&mut flow));
        assert_eq!(view.size(&flow, &flow.nodes()[0]), expanded);
        assert_eq!(view.world_anchor(&flow, NO), Some(Vec2::new(180., 180.)));
        assert!(history.redo(&mut flow));
        assert_eq!(view.world_anchor(&flow, NO), Some(Vec2::new(180., 20.)));
    }

    #[test]
    fn folded_frames_drive_fit_marquee_motion_and_wire_drops() {
        let (mut nodes, edges) = branch().into_parts();
        for card in &mut nodes {
            card.collapsed = true;
        }
        let flow = Flow::try_new(nodes, edges).unwrap();
        let mut view = FlowState::default();
        let pane = Vec2::new(820., 160.);
        view.fit_view(&flow, pane, 0.);
        assert_eq!(view.screen(Vec2::new(-10., 20.)), Vec2::ZERO);
        assert_eq!(view.screen(Vec2::new(400., 100.)), pane);
        let a = view.screen(Vec2::new(300., 20.));
        let b = view.screen(Vec2::new(400., 60.));
        view.press(&flow, Press::Marquee, a);
        assert_eq!(view.release(&flow, b), None);
        assert_eq!(view.selection(), &HashSet::from([INPUT.node]));

        let no = view.screen(Vec2::new(90., 80.));
        let input = view.screen(Vec2::new(300., 40.));
        let grab = view.screen(Vec2::new(20., 80.));
        let delta = Vec2::new(40., 20.);
        view.press(&flow, Press::Header(YES.node), grab);
        view.drag(&flow, grab + delta);
        assert_eq!(view.anchor(&flow, NO), Some(no + delta));
        assert_eq!(
            view.release(&flow, grab + delta).unwrap().edit,
            Edit::Move(vec![(YES.node, Vec2::new(10., 30.))])
        );

        view.press(&flow, Press::Handle(INPUT), input);
        view.drag(&flow, no);
        let preview = view.preview(&flow).unwrap();
        assert!(preview.valid);
        assert_eq!((preview.start, preview.end), (no, input));
        assert_eq!(
            view.release(&flow, no).unwrap().edit,
            Edit::Connect(Connection {
                source: NO,
                target: INPUT,
            })
        );

        let hidden = Vec2::new(350., 90.);
        view.press(&flow, Press::Handle(NO), no);
        let point = view.screen(hidden);
        view.drag(&flow, point);
        assert_eq!(view.preview(&flow).unwrap().candidate, None);
        assert!(matches!(
            view.release(&flow, point).unwrap().edit,
            Edit::InsertAt { position, .. } if position == hidden
        ));
    }

    #[test]
    fn folded_height_has_one_row_minimum_but_never_grows_a_short_card() {
        let mut card = node(YES.node, None, Vec2::ZERO);
        card.collapsed = true;
        let mut flow = Flow::<_, ()>::try_new(vec![card], vec![]).unwrap();
        let view = FlowState::default();
        assert_eq!(view.size(&flow, &flow.nodes()[0]).y, HEADER_HEIGHT);
        let mut short = node(INPUT.node, None, Vec2::ZERO);
        short.size.y = 60.;
        short.handles = vec![handle(SPARE, 0.5), handle(INPUT, 0.5)];
        short.collapsed = true;
        flow.insert(flow.revision(), short, None).unwrap();
        assert_eq!(view.size(&flow, &flow.nodes()[1]).y, 60.);
        assert_eq!(view.world_anchor(&flow, SPARE), Some(Vec2::new(0., 15.)));
        assert_eq!(view.world_anchor(&flow, INPUT), Some(Vec2::new(0., 45.)));
    }

    #[test]
    fn reroutes_cannot_be_folded_on_load_insert_or_edit() {
        let mut relay = node(ROOT, None, Vec2::ZERO);
        relay.shape = crate::NodeShape::Reroute;
        let source = Handle {
            key: 0,
            ..handle(YES, 0.5)
        };
        let target = Handle {
            role: Role::Target,
            single: true,
            ..source
        };
        relay.handles = vec![source, target];
        relay.collapsed = true;
        assert_eq!(
            Flow::<_, ()>::try_new(vec![relay.clone()], vec![]).unwrap_err(),
            FlowError::InvalidStructure
        );
        let mut flow = branch();
        let base = flow.revision();
        assert_eq!(
            flow.insert(base, relay.clone(), None),
            Err(FlowError::InvalidStructure)
        );
        relay.collapsed = false;
        flow.insert(base, relay, None).unwrap();
        let base = flow.revision();
        let edit = Edit::Collapse {
            node: ROOT,
            collapsed: true,
        };
        assert_eq!(
            flow.apply(EditRequest { base, edit }, None),
            Err(FlowError::InvalidStructure)
        );
        assert_eq!(flow.revision(), base);
        assert!(!flow.node(ROOT).unwrap().collapsed);
    }

    #[test]
    fn group_folds_round_trip_without_resizing_or_admitting_document_handles() {
        let mut group = node(ROOT, None, Vec2::ZERO);
        group.shape = crate::NodeShape::Group;
        group.collapsed = true;
        let expanded = group.size;
        let mut flow = branch();
        flow.insert(flow.revision(), group.clone(), None).unwrap();
        group.handles.push(handle(INPUT, 0.5));
        assert_eq!(
            Flow::<_, ()>::try_new(vec![group], vec![]).unwrap_err(),
            FlowError::InvalidStructure
        );
        let mut history = crate::History::new(2);
        let view = FlowState::default();
        let base = flow.revision();
        let edit = Edit::Resize {
            node: ROOT,
            size: Vec2::new(120., 140.),
        };
        assert_eq!(
            flow.apply(EditRequest { base, edit }, None),
            Err(FlowError::InvalidGeometry(ROOT))
        );
        let edit = Edit::Collapse {
            node: ROOT,
            collapsed: false,
        };
        history
            .apply(&mut flow, EditRequest { base, edit }, None)
            .unwrap();
        assert!(!flow.node(ROOT).unwrap().collapsed);
        assert!(history.undo(&mut flow));
        let folded = flow.node(ROOT).unwrap();
        assert!(folded.collapsed);
        assert_eq!(view.size(&flow, folded), expanded);
        assert!(history.redo(&mut flow));
        let group = flow.node(ROOT).unwrap();
        assert!(!group.collapsed);
        assert_eq!(group.size, expanded);
    }

    #[test]
    fn reverse_drop_snaps_to_the_distinct_output_and_requires_approval() {
        let mut flow = branch();
        let mut view = FlowState::default();
        let input = view.anchor(&flow, INPUT).unwrap();
        let no = view.anchor(&flow, NO).unwrap();
        let near = no + Vec2::new(8., 0.);
        view.press(&flow, Press::Handle(INPUT), input);
        view.drag(&flow, near);
        let preview = view.preview(&flow).unwrap();
        assert!(preview.valid);
        assert_eq!(
            (preview.start, preview.end, preview.candidate),
            (no, input, Some(NO))
        );
        let request = view.release(&flow, near).unwrap();
        let connection = Connection {
            source: NO,
            target: INPUT,
        };
        assert_eq!(request.edit, Edit::Connect(connection));
        assert!(view.preview(&flow).is_none());
        assert_eq!(flow.edges().len(), 1);
        assert_eq!(
            flow.apply(request.clone(), Some((EdgeId(1), ()))),
            Err(FlowError::DuplicateEdge(EdgeId(1)))
        );
        flow.apply(request, Some((EdgeId(2), ()))).unwrap();
        assert_eq!(flow.edges()[1].connection, connection);
        view.press(&flow, Press::Handle(NO), no);
        view.drag(&flow, input);
        assert!(!view.preview(&flow).unwrap().valid);
        assert_eq!(view.release(&flow, input), None);
    }

    const SPARE: Endpoint = Endpoint { key: 2, ..INPUT };
    const BAD: Endpoint = Endpoint { key: 3, ..INPUT };
    const NEXT: Endpoint = Endpoint {
        node: NodeId(3),
        ..INPUT
    };
    const SAME: Endpoint = Endpoint {
        node: YES.node,
        ..INPUT
    };

    fn typed() -> Flow<(), &'static str> {
        let (mut nodes, edges) = branch().into_parts();
        for output in &mut nodes[0].handles {
            output.socket = Socket(1);
        }
        nodes[0].handles.push(handle(SAME, 0.5));
        let single = Handle {
            socket: Socket(1),
            single: true,
            ..handle(INPUT, 0.2)
        };
        nodes[1].handles = vec![
            single,
            Handle {
                socket: Socket(2),
                ..handle(BAD, 0.5)
            },
            handle(SPARE, 0.8),
        ];
        nodes.push(Node {
            handles: vec![Handle {
                offset: 0.5,
                ..single
            }],
            ..node(NEXT.node, None, Vec2::new(500., 20.))
        });
        let edge = Edge {
            id: edges[0].id,
            connection: edges[0].connection,
            data: "original",
        };
        Flow::try_new(nodes, vec![edge]).unwrap()
    }

    #[test]
    fn conversion_is_directed_in_both_drag_directions_and_never_applies_as_a_wire() {
        let mut flow = typed();
        let mut view = FlowState::default();
        let base = flow.revision();
        let connection = Connection {
            source: NO,
            target: BAD,
        };
        let start = view.anchor(&flow, NO).unwrap();
        let end = view.anchor(&flow, BAD).unwrap();
        view.press(&flow, Press::Handle(NO), start);
        assert!(!view.can_drop(&flow, BAD));
        assert_eq!(view.release(&flow, end), None);
        view.set_conversion_policy(|from, to| (from, to) == (Socket(2), Socket(1)));
        view.press(&flow, Press::Handle(BAD), end);
        assert_eq!(view.release(&flow, start), None);

        view.set_conversion_policy(|from, to| (from, to) == (Socket(1), Socket(2)));
        for (from, to) in [(NO, BAD), (BAD, NO)] {
            let at = view.anchor(&flow, to).unwrap();
            view.press(
                &flow,
                Press::Handle(from),
                view.anchor(&flow, from).unwrap(),
            );
            view.drag(&flow, at);
            assert!(view.can_drop(&flow, to));
            let preview = view.preview(&flow).unwrap();
            assert!(preview.valid);
            assert_eq!((preview.start, preview.end), (start, end));
            let proposal = view.release(&flow, at).unwrap();
            assert_eq!(proposal.base, base);
            assert_eq!(
                proposal.edit,
                Edit::Convert {
                    connection,
                    edge: None
                }
            );
            assert_eq!(flow.apply(proposal, None), Err(FlowError::HostOnlyEdit));
        }
        let edit = Edit::Connect(connection);
        assert_eq!(
            flow.apply(EditRequest { base, edit }, Some((EdgeId(2), "raw"))),
            Err(FlowError::IncompatibleSockets(connection))
        );
        let edge = EdgeId(1);
        let connection = Connection {
            source: YES,
            ..connection
        };
        let input = view.anchor(&flow, INPUT).unwrap();
        view.press(&flow, Press::Handle(INPUT), input);
        assert_eq!(
            view.release(&flow, end).unwrap().edit,
            Edit::Convert {
                connection,
                edge: Some(edge)
            }
        );
        let edit = Edit::Reconnect { edge, connection };
        assert_eq!(
            flow.apply(EditRequest { base, edit }, None),
            Err(FlowError::IncompatibleSockets(connection))
        );
        assert_eq!(flow.revision(), base);
        assert_eq!(flow.edge(edge).unwrap().connection.target, INPUT);

        // The earlier convertible port must not hide the direct wildcard on a body drop.
        view.press(&flow, Press::Handle(NO), start);
        assert_eq!(
            view.release(&flow, Vec2::new(350., 70.)).unwrap().edit,
            Edit::Connect(Connection {
                source: NO,
                target: SPARE
            })
        );
    }

    #[test]
    fn conversion_replaces_only_an_explicit_input_and_never_steals_a_second_wire() {
        let (mut nodes, edges) = typed().into_parts();
        nodes[0].handles[1].socket = Socket(2);
        nodes[0].handles[2].socket = Socket(1);
        nodes[1].handles.truncate(1);
        nodes[2].handles[0].socket = Socket(2);
        let mut flow = Flow::try_new(nodes, edges).unwrap();
        let mut view = FlowState::default();
        view.set_conversion_policy(|_, _| true);
        let no = view.anchor(&flow, NO).unwrap();
        let body = Vec2::new(350., 70.);
        let input = view.anchor(&flow, INPUT).unwrap();
        let next = view.anchor(&flow, NEXT).unwrap();
        view.press(&flow, Press::Handle(YES), view.anchor(&flow, YES).unwrap());
        assert_eq!(
            view.release(&flow, next + Vec2::new(50., 0.)).unwrap().edit,
            Edit::Convert {
                connection: Connection {
                    source: YES,
                    target: NEXT
                },
                edge: None
            }
        );

        view.press(&flow, Press::Handle(NO), no);
        let direct = view.release(&flow, next).unwrap();
        flow.apply(direct, Some((EdgeId(2), "other"))).unwrap();
        let replace = Edit::Convert {
            connection: Connection {
                source: NO,
                target: INPUT,
            },
            edge: Some(EdgeId(1)),
        };
        view.press(&flow, Press::Handle(NO), no);
        assert!(!view.can_drop(&flow, SAME));
        assert!(!view.can_drop(&flow, YES));
        assert_eq!(view.release(&flow, body), None);
        view.press(&flow, Press::Handle(NO), no);
        assert_eq!(view.release(&flow, input).unwrap().edit, replace);
        view.press(&flow, Press::Fresh(INPUT), input);
        assert_eq!(view.release(&flow, no).unwrap().edit, replace);
        view.press(&flow, Press::Handle(NEXT), next);
        assert!(!view.can_drop(&flow, INPUT));
        assert_eq!(view.release(&flow, input), None);
    }

    #[test]
    fn single_input_drag_moves_its_target_and_fresh_drop_replaces_its_source() {
        let mut flow = typed();
        let mut view = FlowState::default();
        let input = view.anchor(&flow, INPUT).unwrap();
        let next = view.anchor(&flow, NEXT).unwrap();
        let no = view.anchor(&flow, NO).unwrap();
        let edge = EdgeId(1);
        view.press(&flow, Press::Handle(INPUT), input);
        view.drag(&flow, next);
        let p = view.preview(&flow).unwrap();
        assert_eq!(
            p.wire,
            Wire {
                fixed: YES,
                edge: Some(edge)
            }
        );
        assert!(p.valid && view.can_drop(&flow, NEXT));
        assert!(!view.can_drop(&flow, INPUT));
        let request = view.release(&flow, next).unwrap();
        assert_eq!(flow.edges()[0].connection.target, INPUT);
        flow.apply(request, None).unwrap();
        assert_eq!(flow.edges()[0].connection.target, NEXT);

        view.press(&flow, Press::Handle(NO), no);
        assert!(view.can_drop(&flow, NEXT));
        let replace = view.release(&flow, next).unwrap();
        let connection = Connection {
            source: NO,
            target: NEXT,
        };
        assert_eq!(replace.edit, Edit::Reconnect { edge, connection });
        flow.apply(replace, None).unwrap();
        assert_eq!(flow.edges()[0].connection, connection);
        assert_eq!(
            (flow.edges()[0].id, flow.edges()[0].data),
            (edge, "original")
        );

        view.press(&flow, Press::Fresh(NEXT), next);
        assert_eq!(view.preview(&flow).unwrap().wire.fixed, NEXT);
        let position = Vec2::new(180., 200.);
        assert_eq!(
            view.release(&flow, position).unwrap().edit,
            Edit::InsertAt {
                position,
                wire: Some(Wire {
                    fixed: NEXT,
                    edge: Some(edge)
                }),
            }
        );
        view.press(&flow, Press::Fresh(NEXT), next);
        let yes = view.anchor(&flow, YES).unwrap();
        let reverse = view.release(&flow, yes).unwrap();
        flow.apply(reverse, None).unwrap();
        assert_eq!(flow.edges()[0].connection.source, YES);
        assert_eq!(flow.edges().len(), 1);
    }

    #[test]
    fn selected_wire_moves_either_end_and_delete_keeps_both_nodes() {
        let mut flow = typed();
        let mut view = FlowState::default();
        let edge = EdgeId(1);
        view.press(&flow, Press::Toggle(YES.node), Vec2::ZERO);
        view.press(&flow, Press::Edge(edge), Vec2::ZERO);
        assert!(view.selection().is_empty());
        assert_eq!(view.selected_edge(), Some(edge));
        for (from, to) in [(YES, NO), (INPUT, SPARE)] {
            let start = view.anchor(&flow, from).unwrap();
            let end = view.anchor(&flow, to).unwrap();
            view.press(&flow, Press::Handle(from), start);
            assert_eq!(view.delete_selection(&flow), None);
            let request = view.release(&flow, end).unwrap();
            flow.apply(request, None).unwrap();
            view.reconcile(&flow);
        }
        assert_eq!(
            flow.edges()[0].connection,
            Connection {
                source: NO,
                target: SPARE
            }
        );
        let no = view.anchor(&flow, NO).unwrap();
        let next = view.anchor(&flow, NEXT).unwrap();
        view.press(&flow, Press::Fresh(NO), no);
        let fan_out = view.release(&flow, next).unwrap();
        flow.apply(fan_out, Some((EdgeId(2), "other"))).unwrap();
        assert_eq!(flow.degree(NO), 2);
        assert_eq!(flow.degree(YES), 0);
        assert_eq!(flow.incoming_single(NEXT).unwrap().connection.source, NO);
        let delete = view.delete_selection(&flow).unwrap();
        assert_eq!(delete.edit, Edit::Disconnect(edge));
        flow.apply(delete, None).unwrap();
        view.reconcile(&flow);
        assert_eq!(view.selected_edge(), None);
        assert_eq!(flow.edges().len(), 1);
        assert_eq!(flow.edges()[0].data, "other");
        assert!(flow.handle(NO).is_some() && flow.handle(SPARE).is_some());
        assert_eq!(flow.degree(NO), 1);
        assert_eq!(flow.degree(SPARE), 0);
        view.press(&flow, Press::Handle(NEXT), next);
        assert_eq!(view.preview(&flow).unwrap().wire.fixed, NO);
    }

    #[test]
    fn a_pasted_card_covers_earlier_sockets_but_a_group_frame_does_not() {
        let mut flow = branch();
        let mut view = FlowState::default();
        let input = view.anchor(&flow, INPUT).unwrap();
        let no = view.anchor(&flow, NO).unwrap();
        let mut overlay = node(NodeId(9), None, input - Vec2::new(30., 20.));
        overlay.shape = crate::NodeShape::Group;
        flow.insert(flow.revision(), overlay, None).unwrap();
        view.press(&flow, Press::Handle(NO), no);
        assert!(matches!(
            view.release(&flow, input).unwrap().edit,
            Edit::Connect(_)
        ));
        let card = node(NodeId(10), None, input - Vec2::new(30., 20.));
        flow.insert(flow.revision(), card, None).unwrap();
        view.press(&flow, Press::Handle(NO), no);
        view.drag(&flow, input);
        assert_eq!(view.preview(&flow).unwrap().candidate, None);
        assert_eq!(view.release(&flow, input), None);
    }

    #[test]
    fn body_skips_occupied_and_incompatible_inputs_but_explicit_hits_do_not_fall_through() {
        let flow = typed();
        let mut view = FlowState::default();
        let no = view.anchor(&flow, NO).unwrap();
        let body = Vec2::new(350., 70.);
        view.press(&flow, Press::Handle(NO), no);
        view.drag(&flow, body);
        let p = view.preview(&flow).unwrap();
        assert!(p.valid);
        assert_eq!(p.candidate, Some(SPARE));
        assert_eq!(p.end, view.anchor(&flow, SPARE).unwrap());
        assert_eq!(
            view.release(&flow, body).unwrap().edit,
            Edit::Connect(Connection {
                source: NO,
                target: SPARE
            })
        );
        for (from, invalid) in [(NO, BAD), (NO, SAME), (NO, YES), (YES, INPUT)] {
            let start = view.anchor(&flow, from).unwrap();
            let end = view.anchor(&flow, invalid).unwrap();
            view.press(&flow, Press::Handle(from), start);
            view.drag(&flow, end);
            assert!(!view.can_drop(&flow, invalid));
            let p = view.preview(&flow).unwrap();
            assert_eq!(p.candidate, Some(invalid));
            assert!(!p.valid);
            assert_eq!(view.release(&flow, end), None);
        }
        view.press(&flow, Press::Handle(NO), no);
        assert_eq!(view.release(&flow, Vec2::new(40., 70.)), None);
    }

    #[test]
    fn moving_an_edge_never_evicts_an_unrelated_wire_even_on_direct_apply() {
        let mut flow = typed();
        let mut view = FlowState::default();
        let no = view.anchor(&flow, NO).unwrap();
        let input = view.anchor(&flow, INPUT).unwrap();
        let next = view.anchor(&flow, NEXT).unwrap();
        view.press(&flow, Press::Handle(NO), no);
        let add = view.release(&flow, next).unwrap();
        flow.apply(add, Some((EdgeId(2), "other"))).unwrap();
        view.press(&flow, Press::Handle(INPUT), input);
        assert!(!view.can_drop(&flow, NEXT));
        assert_eq!(view.release(&flow, next), None);
        let base = flow.revision();
        let connection = Connection {
            source: YES,
            target: NEXT,
        };
        let edit = Edit::Reconnect {
            edge: EdgeId(1),
            connection,
        };
        assert_eq!(
            flow.apply(EditRequest { base, edit }, None),
            Err(FlowError::OccupiedInput(NEXT))
        );
        let edit = Edit::Connect(connection);
        assert_eq!(
            flow.apply(EditRequest { base, edit }, Some((EdgeId(3), "third"))),
            Err(FlowError::OccupiedInput(NEXT))
        );
        assert_eq!(flow.revision(), base);
        assert_eq!(flow.edges()[0].connection.target, INPUT);
        assert_eq!(flow.edges()[1].connection.source, NO);
    }

    #[test]
    fn blank_drop_is_only_a_world_space_proposal_and_insert_rolls_back_bad_attachments() {
        let mut flow = typed();
        let mut view = FlowState::default();
        view.zoom_at(Vec2::ZERO, 2.);
        view.pan_by(Vec2::new(10., -20.));
        let input = view.anchor(&flow, INPUT).unwrap();
        let position = Vec2::new(180., 200.);
        let blank = view.screen(position);
        view.press(&flow, Press::Handle(INPUT), input);
        assert_eq!(view.release(&flow, input), None);
        view.press(&flow, Press::Handle(INPUT), input);
        view.drag(&flow, blank);
        view.cancel();
        assert_eq!(view.release(&flow, blank), None);
        view.press(&flow, Press::Handle(INPUT), input);
        let request = view.release(&flow, blank).unwrap();
        let base = request.base;
        let edge = EdgeId(1);
        assert_eq!(
            request.edit,
            Edit::InsertAt {
                position,
                wire: Some(Wire {
                    fixed: YES,
                    edge: Some(edge)
                }),
            }
        );
        assert_eq!(flow.apply(request, None), Err(FlowError::HostOnlyEdit));
        let target = Endpoint {
            node: ROOT,
            ..INPUT
        };
        let new_node = |socket| Node {
            handles: vec![Handle {
                socket,
                ..handle(target, 0.5)
            }],
            ..node(ROOT, Some(INPUT.node), Vec2::new(10., 20.))
        };
        let link = |source, target| {
            Some(Attachment::Reconnect {
                edge,
                connection: Connection { source, target },
            })
        };
        for (socket, attachment) in [
            (Socket(2), link(YES, target)),
            (Socket(1), link(NO, target)),
            (Socket(1), link(NO, INPUT)),
        ] {
            assert!(flow.insert(base, new_node(socket), attachment).is_err());
            assert_eq!(flow.revision(), base);
            assert!(flow.handle(target).is_none());
            assert_eq!(flow.nodes().len(), 3);
            assert_eq!(flow.edges()[0].connection.target, INPUT);
        }
        flow.insert(base, new_node(Socket(1)), link(YES, target))
            .unwrap();
        assert_eq!(flow.edges()[0].connection.target, target);
        assert_eq!(flow.edges()[0].data, "original");
        assert_eq!(view.world_anchor(&flow, target), Some(Vec2::new(310., 90.)));
        assert_eq!(
            flow.insert(base, new_node(Socket(1)), None),
            Err(FlowError::StaleRevision)
        );
    }

    #[test]
    fn insert_new_wire_retries_after_bad_handles_and_duplicate_edge_id() {
        let mut flow = typed();
        let base = flow.revision();
        let source = Endpoint { node: ROOT, ..YES };
        let mut added = node(ROOT, None, Vec2::ZERO);
        added.handles = vec![handle(source, 0.5); 2];
        let attachment = |id| {
            Some(Attachment::New(Edge {
                id,
                connection: Connection {
                    source,
                    target: NEXT,
                },
                data: "new",
            }))
        };
        assert_eq!(
            flow.insert(base, added.clone(), attachment(EdgeId(2))),
            Err(FlowError::DuplicateHandle(source))
        );
        added.handles.pop();
        assert_eq!(
            flow.insert(base, added.clone(), attachment(EdgeId(1))),
            Err(FlowError::DuplicateEdge(EdgeId(1)))
        );
        assert!(flow.handle(source).is_none());
        flow.insert(base, added, attachment(EdgeId(2))).unwrap();
        assert_eq!(flow.edges()[1].connection.source, source);
        assert_eq!(flow.edges()[1].data, "new");
        assert_ne!(flow.revision(), base);
    }

    #[test]
    fn replacement_and_intervening_edits_invalidate_gestures_and_delayed_requests() {
        let flow = branch();
        let mut replacement = branch();
        let mut view = FlowState::default();
        let start = Vec2::new(10., 25.);
        let end = Vec2::new(40., 45.);
        view.press(&flow, Press::Header(YES.node), start);
        let delayed = view.release(&flow, end).unwrap();
        assert_eq!(
            replacement.apply(delayed, None),
            Err(FlowError::StaleRevision)
        );
        view.press(&flow, Press::Header(YES.node), start);
        view.drag(&flow, end);
        assert_eq!(view.anchor(&replacement, NO), Some(Vec2::new(90., 95.)));
        assert_eq!(view.release(&replacement, end), None);
        assert!(!view.active());
        view.press(&replacement, Press::Header(YES.node), start);
        let accepted = view.release(&replacement, end).unwrap();
        let no = view.anchor(&replacement, NO).unwrap();
        let input = view.anchor(&replacement, INPUT).unwrap();
        view.press(&replacement, Press::Handle(NO), no);
        replacement.apply(accepted.clone(), None).unwrap();
        assert_eq!(view.release(&replacement, input), None);
        assert_eq!(
            replacement.apply(accepted, None),
            Err(FlowError::StaleRevision)
        );
    }

    const MIDDLE: NodeId = NodeId(3);
    const ROOT: NodeId = NodeId(4);

    fn nested() -> Flow<(), ()> {
        let Flow {
            mut nodes, edges, ..
        } = branch();
        nodes[0].parent = Some(MIDDLE);
        nodes.push(node(MIDDLE, Some(ROOT), Vec2::new(20., 10.)));
        nodes.push(node(ROOT, None, Vec2::new(-100., -60.)));
        Flow::try_new(nodes, edges).unwrap()
    }

    #[test]
    fn invalid_parents_and_world_overflow_are_rejected() {
        let child = || node(MIDDLE, Some(ROOT), Vec2::ZERO);
        assert_eq!(
            Flow::<_, ()>::try_new(vec![child()], vec![]).unwrap_err(),
            FlowError::MissingNode(ROOT)
        );
        let cycle = vec![child(), node(ROOT, Some(MIDDLE), Vec2::ZERO)];
        assert_eq!(
            Flow::<_, ()>::try_new(cycle, vec![]).unwrap_err(),
            FlowError::ParentCycle(MIDDLE)
        );
        let far = Vec2::new(f32::MAX, 0.);
        let nodes = vec![node(MIDDLE, Some(ROOT), far), node(ROOT, None, Vec2::ZERO)];
        let mut flow = Flow::<_, ()>::try_new(nodes, vec![]).unwrap();
        let request = EditRequest {
            base: flow.revision,
            edit: Edit::Move(vec![(ROOT, far)]),
        };
        assert_eq!(
            flow.apply(request, None),
            Err(FlowError::InvalidGeometry(MIDDLE))
        );
        assert_eq!(flow.nodes()[1].position, Vec2::ZERO);
    }

    #[test]
    fn selected_roots_move_once_even_when_grabbing_a_nested_child() {
        let mut flow = nested();
        let mut view = FlowState::default();
        let start = Vec2::new(-90., -30.);
        let delta = Vec2::new(20., -10.);
        assert_eq!(view.position(&flow, &flow.nodes()[0]), start);
        for id in [ROOT, YES.node, INPUT.node] {
            view.press(&flow, Press::Toggle(id), start);
        }
        view.press(&flow, Press::Header(YES.node), start);
        view.drag(&flow, start + delta);
        assert_eq!(view.position(&flow, &flow.nodes()[0]), start + delta);
        assert_eq!(
            view.position(&flow, &flow.nodes()[2]),
            Vec2::new(-60., -60.)
        );
        assert_eq!(view.anchor(&flow, NO), Some(Vec2::new(30., 35.)));
        let request = view.release(&flow, start + delta).unwrap();
        assert_eq!(
            request.edit,
            Edit::Move(vec![
                (INPUT.node, Vec2::new(320., 10.)),
                (ROOT, Vec2::new(-80., -70.)),
            ])
        );
        assert_eq!(view.position(&flow, &flow.nodes()[0]), start);
        flow.apply(request, None).unwrap();
        view.reconcile(&flow);
        assert_eq!(view.position(&flow, &flow.nodes()[0]), start + delta);
        assert_eq!(flow.nodes()[0].position, Vec2::new(-10., 20.));
        for id in [ROOT, INPUT.node] {
            view.press(&flow, Press::Toggle(id), start);
        }
        assert_eq!(view.selection(), &HashSet::from([YES.node]));
        view.press(&flow, Press::Header(YES.node), start + delta);
        let request = view.release(&flow, start).unwrap();
        assert_eq!(
            request.edit,
            Edit::Move(vec![(YES.node, Vec2::new(-30., 30.))])
        );
        flow.apply(request, None).unwrap();
        assert_eq!(view.position(&flow, &flow.nodes()[0]), start);
    }

    #[test]
    fn malformed_edits_preserve_geometry_edges_and_the_pending_delete() {
        let mut flow = nested();
        let mut view = FlowState::default();
        view.press(&flow, Press::Toggle(ROOT), Vec2::ZERO);
        view.press(&flow, Press::Toggle(YES.node), Vec2::ZERO);
        let delete = view.delete_selection(&flow).unwrap();
        let root = (ROOT, Vec2::ZERO);
        for edit in [
            Edit::Move(vec![]),
            Edit::Move(vec![root, root]),
            Edit::Move(vec![root, (YES.node, Vec2::ZERO)]),
            Edit::Move(vec![root, (INPUT.node, Vec2::new(f32::NAN, 0.))]),
            Edit::Resize {
                node: INPUT.node,
                size: Vec2::new(39., 100.),
            },
            Edit::Delete(vec![ROOT, NodeId(999)]),
            Edit::Delete(vec![ROOT, ROOT]),
        ] {
            let request = EditRequest {
                base: delete.base,
                edit,
            };
            assert!(flow.apply(request, None).is_err());
            assert_eq!(flow.nodes()[3].position, Vec2::new(-100., -60.));
            assert_eq!(flow.nodes()[1].size, Vec2::new(100., 100.));
            assert_eq!(view.anchor(&flow, NO), Some(Vec2::new(10., 45.)));
            assert_eq!(flow.edges()[0].connection.source, YES);
        }
        flow.apply(delete, None).unwrap();
        view.reconcile(&flow);
        assert!(view.selection().is_empty());
        assert!(view.delete_selection(&flow).is_none());
        assert!(flow.edges().is_empty());
        assert_eq!(flow.nodes().len(), 1);
        assert_eq!(view.anchor(&flow, NO), None);
        assert_eq!(view.anchor(&flow, INPUT), Some(Vec2::new(300., 70.)));
    }

    #[test]
    fn reverse_marquee_uses_projected_frames_and_cancels_without_reselecting() {
        let flow = branch();
        let mut view = FlowState::default();
        view.zoom_at(Vec2::ZERO, 2.);
        view.pan_by(Vec2::new(100., -20.));
        let a = view.screen(Vec2::new(310., 120.));
        let b = view.screen(Vec2::new(-10., 20.));
        view.press(&flow, Press::Marquee, a);
        view.drag(&flow, b);
        assert_eq!(view.marquee(), Some(Rect::new(b, a)));
        assert_eq!(view.release(&flow, b), None);
        assert_eq!(view.selection(), &HashSet::from([YES.node]));
        view.set_partial_marquee(true);
        view.press(&flow, Press::Marquee, a);
        view.drag(&flow, b);
        view.cancel();
        assert_eq!(view.marquee(), None);
        assert_eq!(view.release(&flow, b), None);
        assert_eq!(view.selection(), &HashSet::from([YES.node]));
        view.press(&flow, Press::Marquee, a);
        assert_eq!(view.release(&flow, b), None);
        assert_eq!(view.selection(), &HashSet::from([YES.node, INPUT.node]));
        let replacement = branch();
        assert!(view.delete_selection(&replacement).is_none());
        view.reconcile(&replacement);
        assert!(view.selection().is_empty());
    }

    #[test]
    fn resize_preview_updates_handles_and_bounds_but_only_release_proposes_a_size() {
        let mut flow = branch();
        let mut view = FlowState::default();
        view.zoom_at(Vec2::ZERO, 2.);
        let start = view.screen(Vec2::new(90., 120.));
        let end = start + Vec2::new(-200., 40.);
        let node = &flow.nodes()[0];
        view.press(&flow, Press::Resize(node.id), start);
        view.drag(&flow, end);
        assert_eq!(view.size(&flow, node), Vec2::new(40., 120.));
        assert_eq!(view.anchor(&flow, NO), Some(Vec2::new(60., 220.)));
        assert_eq!(view.bounds(&flow).unwrap().max, Vec2::new(400., 140.));
        view.cancel();
        assert_eq!(view.release(&flow, end), None);
        assert_eq!(view.size(&flow, node), node.size);
        view.press(&flow, Press::Resize(node.id), start);
        let request = view.release(&flow, end).unwrap();
        assert_eq!(view.size(&flow, node), node.size);
        view.press(&flow, Press::Resize(node.id), start);
        flow.apply(request, None).unwrap();
        assert_eq!(view.release(&flow, start + Vec2::new(60., 20.)), None);
        assert_eq!(flow.nodes()[0].size, Vec2::new(40., 120.));
        assert_eq!(flow.nodes()[1].size, Vec2::new(100., 100.));
        assert!(view.selected(YES.node));
    }

    #[test]
    fn wide_graph_fits_the_opted_in_camera_and_keeps_its_zoom_pivot() {
        let flow = branch();
        let mut view = FlowState::default();
        let pane = Vec2::new(102.5, 80.);
        view.set_min_zoom(0.125);
        view.fit_view(&flow, pane, 0.);
        let bounds = view.bounds(&flow).unwrap();
        assert_eq!(view.screen(bounds.min), Vec2::new(0., 27.5));
        assert_eq!(view.screen(bounds.max), Vec2::new(102.5, 52.5));
        let pivot = pane * 0.5;
        view.zoom_at(pivot, 0.01);
        assert_eq!(view.zoom(), 0.125);
        assert_eq!(view.screen(bounds.center()), pivot);
        let origin = view.world(Vec2::ZERO);
        view.set_min_zoom(0.5);
        assert_eq!(view.zoom(), 0.5);
        assert_eq!(view.world(Vec2::ZERO), origin);
    }

    #[test]
    fn fit_centers_negative_bounds_and_minimap_navigation_keeps_the_press_transform() {
        let flow = branch();
        let mut view = FlowState::default();
        let pane = Vec2::new(410., 200.);
        view.fit_view(&flow, pane, 0.);
        let bounds = view.bounds(&flow).unwrap();
        assert_eq!(view.screen(bounds.min), Vec2::new(0., 50.));
        assert_eq!(view.screen(bounds.max), Vec2::new(410., 150.));
        let empty = Flow::<(), ()>::try_new(vec![], vec![]).unwrap();
        view.fit_view(&empty, pane, 0.);
        view.fit_view(&flow, Vec2::new(10., 0.), 0.);
        assert_eq!(view.screen(bounds.center()), pane * 0.5);

        let viewport = Rect::new(view.world(Vec2::ZERO), view.world(pane));
        let frame = Rect::new(Vec2::new(260., 10.), Vec2::new(400., 100.));
        let map = MiniMap::new(bounds, viewport, frame, pane).unwrap();
        let a = map.screen(bounds.min);
        let b = map.screen(bounds.max);
        view.press(&flow, Press::Minimap(map), a);
        assert!((view.world(pane * 0.5) - bounds.min).length() < 0.001);
        view.drag(&flow, b);
        assert_eq!(view.minimap_drag().unwrap().translation, map.translation);
        assert!((view.world(pane * 0.5) - bounds.max).length() < 0.001);
        assert_eq!(view.release(&flow, a), None);
        assert!(view.minimap_drag().is_none());
        assert!((view.world(pane * 0.5) - bounds.min).length() < 0.001);
    }

    #[test]
    fn header_and_anchor_track_world_delta_until_rejection_or_cancel() {
        let flow = branch();
        let node = &flow.nodes()[0];
        for (requested, zoom) in [(0.1, 0.5), (1., 1.), (3., 2.)] {
            let mut view = FlowState::default();
            view.press(&flow, Press::Pane, Vec2::new(20., 10.));
            view.drag(&flow, Vec2::new(50., 30.));
            assert_eq!(view.release(&flow, Vec2::new(70., 40.)), None);
            let pivot = Vec2::new(40., 50.);
            view.zoom_at(pivot, requested);
            assert_eq!(view.screen(node.position), pivot);
            let anchor = pivot + Vec2::new(100., 75.) * zoom;
            assert_eq!(view.anchor(&flow, NO), Some(anchor));
            let press = pivot + Vec2::new(5., 3.);
            let delta = Vec2::new(-24., 10.);
            view.press(&flow, Press::Header(node.id), press);
            view.drag(&flow, press + delta);
            assert_eq!(view.anchor(&flow, NO), Some(anchor + delta));
            let request = view.release(&flow, press + delta * 2.).unwrap();
            assert_eq!(
                request.edit,
                Edit::Move(vec![(node.id, node.position + delta * (2. / zoom))])
            );
            assert_eq!(view.anchor(&flow, NO), Some(anchor));
            view.press(&flow, Press::Handle(NO), anchor);
            view.cancel();
            assert_eq!(
                view.release(&flow, view.anchor(&flow, INPUT).unwrap()),
                None
            );
        }
    }
}
