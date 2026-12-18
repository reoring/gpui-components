use std::{
    collections::{HashMap, HashSet},
    sync::atomic::{AtomicU64, Ordering},
};

use crate::{
    Connection, Edge, EdgeId, Edit, EditRequest, Endpoint, HANDLE_RADIUS, Handle, Node, NodeId,
    Press, Preview, Revision, Role, Vec2,
};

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
    InvalidGeometry(NodeId),
    InvalidOffset(Endpoint),
    WrongDirection(Connection),
    EdgeDataMismatch,
    StaleRevision,
}

fn finite(p: Vec2) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

fn endpoint(node: NodeId, handle: &Handle) -> Endpoint {
    Endpoint {
        node,
        role: handle.role,
        key: handle.key,
    }
}

#[derive(Debug)]
pub struct Flow<N, E> {
    revision: Revision,
    nodes: Vec<Node<N>>,
    edges: Vec<Edge<E>>,
    node_index: HashMap<NodeId, usize>,
    handle_index: HashMap<Endpoint, usize>,
    edge_ids: HashSet<EdgeId>,
    connections: HashSet<(Endpoint, Endpoint)>,
}

impl<N, E> Flow<N, E> {
    pub fn try_new(nodes: Vec<Node<N>>, edges: Vec<Edge<E>>) -> Result<Self, FlowError> {
        let mut node_index = HashMap::with_capacity(nodes.len());
        let mut handle_index = HashMap::new();
        for (i, node) in nodes.iter().enumerate() {
            if node_index.insert(node.id, i).is_some() {
                return Err(FlowError::DuplicateNode(node.id));
            }
            if node.size.x <= 0. || node.size.y <= 0. || !finite(node.position + node.size) {
                return Err(FlowError::InvalidGeometry(node.id));
            }
            for (j, handle) in node.handles.iter().enumerate() {
                let ep = endpoint(node.id, handle);
                if !(0.0..=1.0).contains(&handle.offset) {
                    return Err(FlowError::InvalidOffset(ep));
                }
                if handle_index.insert(ep, j).is_some() {
                    return Err(FlowError::DuplicateHandle(ep));
                }
            }
        }
        let mut flow = Self {
            revision: Revision::fresh(),
            node_index,
            handle_index,
            edge_ids: HashSet::with_capacity(edges.len()),
            connections: HashSet::with_capacity(edges.len()),
            nodes,
            edges,
        };
        for i in 0..flow.edges.len() {
            let edge = &flow.edges[i];
            flow.register_edge(edge.id, edge.connection)?;
        }
        Ok(flow)
    }

    pub fn nodes(&self) -> &[Node<N>] {
        &self.nodes
    }

    pub fn edges(&self) -> &[Edge<E>] {
        &self.edges
    }

    fn validate_connection(&self, c: Connection) -> Result<(), FlowError> {
        if c.source.role != Role::Source || c.target.role != Role::Target {
            return Err(FlowError::WrongDirection(c));
        }
        for ep in [c.source, c.target] {
            if !self.handle_index.contains_key(&ep) {
                return Err(FlowError::MissingHandle(ep));
            }
        }
        if self.connections.contains(&(c.source, c.target)) {
            return Err(FlowError::DuplicateConnection(c));
        }
        Ok(())
    }

    fn register_edge(&mut self, id: EdgeId, c: Connection) -> Result<(), FlowError> {
        self.validate_connection(c)?;
        if !self.edge_ids.insert(id) {
            return Err(FlowError::DuplicateEdge(id));
        }
        self.connections.insert((c.source, c.target));
        Ok(())
    }

    /// Commit a host-approved request. Only a connection needs a fresh edge ID and data.
    pub fn apply(
        &mut self,
        request: EditRequest,
        new_edge: Option<(EdgeId, E)>,
    ) -> Result<(), FlowError> {
        if request.base != self.revision {
            return Err(FlowError::StaleRevision);
        }
        match (request.edit, new_edge) {
            (Edit::Move { node, position }, None) => {
                let &i = self
                    .node_index
                    .get(&node)
                    .ok_or(FlowError::MissingNode(node))?;
                if !finite(position + self.nodes[i].size) {
                    return Err(FlowError::InvalidGeometry(node));
                }
                self.nodes[i].position = position;
            }
            (Edit::Connect(connection), Some((id, data))) => {
                self.register_edge(id, connection)?;
                self.edges.push(Edge {
                    id,
                    connection,
                    data,
                });
            }
            _ => return Err(FlowError::EdgeDataMismatch),
        }
        self.revision = Revision::fresh();
        Ok(())
    }
}

#[derive(Clone, Copy, Debug)]
enum Drag {
    Pan,
    Move {
        node: NodeId,
        press: Vec2,
        world: Vec2,
        moving: bool,
    },
    Connect(Endpoint),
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
    translation: Vec2,
    gesture: Option<Gesture>,
}

impl Default for FlowState {
    fn default() -> Self {
        Self {
            zoom: 1.,
            translation: Vec2::ZERO,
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

    fn world(&self, local: Vec2) -> Vec2 {
        (local - self.translation) * self.zoom.recip()
    }

    pub fn zoom_at(&mut self, local: Vec2, zoom: f32) {
        let zoom = zoom.clamp(0.5, 2.);
        if zoom != self.zoom && !zoom.is_nan() && finite(local) {
            self.translation = local - self.world(local) * zoom;
            self.zoom = zoom;
        }
    }

    pub fn pan_by(&mut self, delta: Vec2) {
        self.translation += delta;
    }

    pub fn position<N, E>(&self, flow: &Flow<N, E>, node: &Node<N>) -> Vec2 {
        if let Some(Gesture {
            drag:
                Drag::Move {
                    node: id,
                    world,
                    moving: true,
                    ..
                },
            local,
            base,
        }) = self.gesture
            && base == flow.revision
            && id == node.id
        {
            return node.position + (self.world(local) - world);
        }
        node.position
    }

    fn center<N, E>(&self, flow: &Flow<N, E>, node: &Node<N>, handle: &Handle) -> Vec2 {
        let size = node.size * self.zoom;
        let x = if handle.role == Role::Source {
            size.x
        } else {
            0.
        };
        self.screen(self.position(flow, node)) + Vec2::new(x, size.y * handle.offset)
    }

    pub fn anchor<N, E>(&self, flow: &Flow<N, E>, ep: Endpoint) -> Option<Vec2> {
        let &i = flow.handle_index.get(&ep)?;
        let node = &flow.nodes[flow.node_index[&ep.node]];
        Some(self.center(flow, node, &node.handles[i]))
    }

    // A direct hit wins in paint order. Otherwise snap to the closest nearby centre.
    fn snap<N, E>(&self, flow: &Flow<N, E>, local: Vec2) -> Option<(Endpoint, Vec2)> {
        let mut nearest = None;
        let mut radius = HANDLE_RADIUS * 2.;
        for node in flow.nodes.iter().rev() {
            for handle in node.handles.iter().rev() {
                let center = self.center(flow, node, handle);
                let distance = (local - center).length();
                if distance <= HANDLE_RADIUS {
                    return Some((endpoint(node.id, handle), center));
                }
                if distance < radius {
                    nearest = Some((endpoint(node.id, handle), center));
                    radius = distance;
                }
            }
        }
        nearest
    }

    fn connection<N, E>(&self, flow: &Flow<N, E>) -> Option<(Preview, Option<Connection>)> {
        let Gesture {
            base,
            local,
            drag: Drag::Connect(from),
        } = self.gesture?
        else {
            return None;
        };
        if base != flow.revision {
            return None;
        }
        let fixed = self.anchor(flow, from)?;
        let hit = self.snap(flow, local);
        let other = hit.map_or(local, |(_, center)| center);
        let candidate = hit.map(|(ep, _)| ep);
        let (start, end) = match from.role {
            Role::Source => (fixed, other),
            Role::Target => (other, fixed),
        };
        let connection = candidate
            .map(|to| match from.role {
                Role::Source => Connection {
                    source: from,
                    target: to,
                },
                Role::Target => Connection {
                    source: to,
                    target: from,
                },
            })
            .filter(|&c| flow.validate_connection(c).is_ok());
        let preview = Preview {
            start,
            end,
            candidate,
            valid: connection.is_some(),
        };
        Some((preview, connection))
    }

    pub fn preview<N, E>(&self, flow: &Flow<N, E>) -> Option<Preview> {
        self.connection(flow).map(|(preview, _)| preview)
    }

    pub fn active(&self) -> bool {
        self.gesture.is_some()
    }

    pub fn cancel(&mut self) {
        self.gesture = None;
    }

    pub fn press<N, E>(&mut self, flow: &Flow<N, E>, owner: Press, local: Vec2) {
        let drag = match owner {
            Press::Pane => Drag::Pan,
            Press::Header(node) if flow.node_index.contains_key(&node) => Drag::Move {
                node,
                press: local,
                world: self.world(local),
                moving: false,
            },
            Press::Handle(ep) if flow.handle_index.contains_key(&ep) => Drag::Connect(ep),
            _ => return self.cancel(),
        };
        self.gesture = Some(Gesture {
            base: flow.revision,
            local,
            drag,
        });
    }

    pub fn drag<N, E>(&mut self, flow: &Flow<N, E>, local: Vec2) {
        let Some(gesture) = &mut self.gesture else {
            return;
        };
        if gesture.base != flow.revision || !finite(local) {
            return self.cancel();
        }
        match &mut gesture.drag {
            Drag::Pan => self.translation += local - gesture.local,
            Drag::Move { press, moving, .. } => *moving |= (local - *press).length() >= 2.,
            Drag::Connect(_) => {}
        }
        gesture.local = local;
    }

    fn request<N, E>(&self, flow: &Flow<N, E>) -> Option<EditRequest> {
        let gesture = self.gesture?;
        let edit = match gesture.drag {
            Drag::Pan => return None,
            Drag::Move { node, .. } => {
                let accepted = &flow.nodes[flow.node_index[&node]];
                let position = self.position(flow, accepted);
                if position == accepted.position {
                    return None;
                }
                Edit::Move { node, position }
            }
            Drag::Connect(_) => Edit::Connect(self.connection(flow)?.1?),
        };
        Some(EditRequest {
            base: gesture.base,
            edit,
        })
    }

    /// Use the actual release point even if the last move event was coalesced.
    pub fn release<N, E>(&mut self, flow: &Flow<N, E>, local: Vec2) -> Option<EditRequest> {
        self.drag(flow, local);
        let request = self.request(flow);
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

    fn branch() -> Flow<(), ()> {
        let handle = |ep: Endpoint, offset| Handle {
            role: ep.role,
            key: ep.key,
            offset,
        };
        let nodes = vec![
            Node {
                id: YES.node,
                position: Vec2::new(-10., 20.),
                size: Vec2::new(100., 100.),
                handles: vec![handle(YES, 0.25), handle(NO, 0.75)],
                data: (),
            },
            Node {
                id: INPUT.node,
                position: Vec2::new(300., 20.),
                size: Vec2::new(100., 100.),
                handles: vec![handle(INPUT, 0.5)],
                data: (),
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
            flow.apply(request, Some((EdgeId(1), ()))),
            Err(FlowError::DuplicateEdge(EdgeId(1)))
        );
        flow.apply(request, Some((EdgeId(2), ()))).unwrap();
        assert_eq!(flow.edges()[1].connection, connection);
        view.press(&flow, Press::Handle(NO), no);
        view.drag(&flow, input);
        assert!(!view.preview(&flow).unwrap().valid);
        assert_eq!(view.release(&flow, input), None);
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
        replacement.apply(accepted, None).unwrap();
        assert_eq!(view.release(&replacement, input), None);
        assert_eq!(
            replacement.apply(accepted, None),
            Err(FlowError::StaleRevision)
        );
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
                Edit::Move {
                    node: node.id,
                    position: node.position + delta * (2. / zoom),
                }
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
