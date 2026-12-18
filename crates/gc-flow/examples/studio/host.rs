use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

use gc_flow::{
    Attachment, Connection, Edge, EdgeId, EdgeRouter, Edit, EditRequest, Endpoint, FlowAppearance,
    FlowError, FlowHost, FlowState, History, MenuTarget, NodeId, NodeRegistry, NodeStatus, Press,
    Role, Route, Socket, Vec2, WorkflowIssue,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    App, AppContext as _, Context, FocusHandle, Hsla, KeyDownEvent, SharedString, Window, rgb,
};

use super::{Card, Document, Page, Sheet, Studio, cards, graph};

const LAYER_TIME: Duration = Duration::from_millis(600);
const MAP_INSET: Vec2 = Vec2::new(12., 76.);

fn map_size(pane: Vec2) -> Vec2 {
    // Leave space for the graph between the floating controls and the map caption.
    Vec2::new(314., 206.) * (pane.x / 1100.).min(pane.y / 960.).clamp(0.5, 1.)
}

/// A local rehearsal schedules dependencies, not model inference. Each layer's
/// outgoing wires transfer together before the next layer can start.
#[derive(Default)]
pub(super) struct Trace {
    layers: HashMap<NodeId, usize>,
    depth: usize,
    layer: usize,
    pass: usize,
    repeats: usize,
    started: Option<Instant>,
    progress: f32,
    issue: Option<WorkflowIssue>,
}

impl Trace {
    fn start(flow: &Document, repeats: usize, now: Instant) -> Self {
        if let Some(issue) = flow.workflow_issues().into_iter().next() {
            return Self {
                issue: Some(issue),
                ..Self::default()
            };
        }
        if flow.nodes().is_empty() {
            return Self::default();
        }

        // Kahn's algorithm, keeping each frontier separate. Count wires, not
        // unique producers: two different sockets can share the same source.
        #[derive(Default)]
        struct Vertex {
            pending: usize,
            outputs: Vec<NodeId>,
        }
        let mut vertices: HashMap<_, _> = flow
            .nodes()
            .iter()
            .map(|n| (n.id, Vertex::default()))
            .collect();
        for edge in flow.edges() {
            let Connection { source, target } = edge.connection;
            vertices
                .get_mut(&source.node)
                .unwrap()
                .outputs
                .push(target.node);
            vertices.get_mut(&target.node).unwrap().pending += 1;
        }
        let mut ready = Vec::with_capacity(vertices.len());
        ready.extend(
            flow.nodes()
                .iter()
                .filter(|n| vertices[&n.id].pending == 0)
                .map(|n| n.id),
        );
        let mut layers = HashMap::with_capacity(vertices.len());
        let mut depth = 0;
        let mut first = 0;
        while first < ready.len() {
            let end = ready.len();
            for index in first..end {
                let id = ready[index];
                layers.insert(id, depth);
                for target in vertices.remove(&id).unwrap().outputs {
                    let consumer = vertices.get_mut(&target).unwrap();
                    consumer.pending -= 1;
                    if consumer.pending == 0 {
                        ready.push(target);
                    }
                }
            }
            depth += 1;
            first = end;
        }
        Self {
            layers,
            depth,
            pass: 1,
            repeats,
            started: Some(now),
            ..Self::default()
        }
    }

    fn cancel(&mut self) {
        self.started = None;
    }

    fn status(&self, id: NodeId) -> NodeStatus {
        if self.issue.as_ref().is_some_and(|issue| issue.node == id) {
            return NodeStatus::Failed;
        }
        match self.layers.get(&id) {
            None => NodeStatus::Idle,
            Some(&layer) if layer < self.layer => NodeStatus::Succeeded,
            Some(_) if self.started.is_none() => NodeStatus::Cancelled,
            Some(&layer) if layer == self.layer => NodeStatus::Running,
            Some(_) => NodeStatus::Queued,
        }
    }

    fn transfer(&self, flow: &Document, id: EdgeId) -> Option<f32> {
        self.started?;
        let source = flow.edge(id)?.connection.source.node;
        (self.status(source) == NodeStatus::Running).then_some(self.progress)
    }

    /// Return true only when the notice changes, not on every animation frame.
    fn advance(&mut self, now: Instant) -> bool {
        let Some(started) = self.started else {
            return false;
        };
        let elapsed = now - started;
        if elapsed < LAYER_TIME {
            self.progress = elapsed.div_duration_f32(LAYER_TIME);
            return false;
        }
        self.layer += 1;
        if self.layer == self.depth && self.pass < self.repeats {
            self.pass += 1;
            self.layer = 0;
        }
        self.started = (self.layer < self.depth).then_some(now);
        self.progress = 0.;
        true
    }

    fn notice(&self, flow: &Document) -> SharedString {
        if let Some(issue) = &self.issue {
            let node = flow.node(issue.node).unwrap();
            let detail = issue
                .port
                .map_or(node.kind.as_str(), |key| node.data.inputs[key as usize]);
            format!("{} · #{} {detail}", issue.message, issue.node.0).into()
        } else if self.depth == 0 {
            "Add a node to rehearse".into()
        } else if self.started.is_some() {
            format!(
                "Rehearsal {}/{} · Layer {}/{}",
                self.pass,
                self.repeats,
                self.layer + 1,
                self.depth
            )
            .into()
        } else if self.layer == self.depth {
            format!(
                "Rehearsal complete · {} nodes × {}",
                self.layers.len(),
                self.pass
            )
            .into()
        } else {
            "Rehearsal cancelled".into()
        }
    }
}

impl Sheet {
    fn new(name: String, flow: Document, pane: Vec2, dirty: bool) -> Self {
        let next_id = flow
            .nodes()
            .iter()
            .map(|n| n.id.0)
            .chain(flow.edges().iter().map(|e| e.id.0))
            .max()
            .unwrap_or(0)
            + 1;
        let mut state = FlowState::default();
        state.set_min_zoom(0.125);
        state.zoom_at(
            Vec2::ZERO,
            (0.81 * (pane.x / 1138.).min(pane.y / 1080.)).clamp(0.55, 0.81),
        );
        state.reconcile(&flow);
        Self {
            name,
            dirty,
            flow,
            state,
            next_id,
            history: History::new(100),
            favorites: Vec::new(),
        }
    }

    fn apply(
        &mut self,
        request: EditRequest,
        pane: Vec2,
        window: &mut Window,
        cx: &mut Context<Studio>,
    ) -> Result<(), FlowError> {
        let Edit::InsertAt { position, wire } = request.edit else {
            let edge =
                matches!(request.edit, Edit::Connect(_)).then_some((EdgeId(self.next_id), ()));
            self.history.apply(&mut self.flow, request, edge)?;
            if edge.is_some() {
                self.next_id += 1;
            }
            return Ok(());
        };
        if request.base != self.flow.revision() {
            return Err(FlowError::StaleRevision);
        }
        let id = NodeId(self.next_id);
        let mut node = graph::new_card(id, position, window, cx);
        let mut origin = position - node.size * 0.5;
        let mut attachment = None;
        if let Some(wire) = wire {
            let fixed = self
                .flow
                .handle(wire.fixed)
                .ok_or(FlowError::MissingHandle(wire.fixed))?;
            let port = node
                .handles
                .iter()
                .find(|p| p.role != fixed.role && p.socket.accepts(fixed.socket))
                .ok_or(FlowError::InvalidAttachment(id))?;
            let endpoint = Endpoint {
                node: id,
                role: port.role,
                key: port.key,
            };
            let (source, target, x) = match port.role {
                Role::Source => (endpoint, wire.fixed, node.size.x),
                Role::Target => (wire.fixed, endpoint, 0.),
            };
            origin = position - Vec2::new(x, port.offset * node.size.y);
            let connection = Connection { source, target };
            attachment = Some(match wire.edge {
                Some(edge) => Attachment::Reconnect { edge, connection },
                None => Attachment::New(Edge {
                    id: EdgeId(self.next_id),
                    connection,
                    data: (),
                }),
            });
        }
        // A drop at the pane edge must leave the new header reachable.
        let local = self.state.screen(origin);
        let size = node.size * self.state.zoom();
        node.position = self.state.world(Vec2::new(
            local.x.clamp(8., (pane.x - size.x - 8.).max(8.)),
            local.y.clamp(68., (pane.y - size.y - 8.).max(68.)),
        ));
        self.history
            .insert(&mut self.flow, request.base, node, attachment)?;
        self.next_id += 1;
        self.state.select_nodes(&self.flow, [id]);
        Ok(())
    }

    fn split(&mut self, edge: EdgeId, at: Vec2) -> Result<(), FlowError> {
        let id = NodeId(self.next_id);
        let relay = Card {
            inputs: vec!["in"],
            outputs: vec!["out"],
            fields: Vec::new(),
        };
        let change = self
            .flow
            .plan_reroute(edge, at, id, relay, EdgeId(self.next_id + 1), ())?;
        self.history.change(&mut self.flow, change)?;
        self.next_id += 2;
        self.state.select_nodes(&self.flow, [id]);
        Ok(())
    }
}

impl Studio {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.observe_window_activation(window, |host, window, cx| {
            if !window.is_window_active() && host.sheet().state.active() {
                host.sheet_mut().state.cancel();
                cx.notify();
            }
        })
        .detach();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search ..."));
        cx.subscribe(&search, |host, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                host.query = input.read(cx).value().trim().to_lowercase().into();
                cx.notify();
            }
        })
        .detach();
        let names = ["mov", "mov2", "mov3", "mov4", "Untitled Workflow", "mov5"];
        let mut host = Self {
            sheets: Vec::with_capacity(names.len()),
            active: 3,
            registry: NodeRegistry::default(),
            focus,
            search,
            query: SharedString::default(),
            page: Page::Parameters,
            panel: true,
            grid: true,
            minimap: true,
            route: Route::Bezier,
            repeats: 1,
            trace: Trace::default(),
            notice: SharedString::default(),
            palette: None,
            scrub: None,
            routes: Default::default(),
        };
        let pane = host.pane_size(window);
        for (index, name) in names.into_iter().enumerate() {
            let flow = graph::document(index, window, cx);
            host.sheets
                .push(Sheet::new(name.into(), flow, pane, index >= 3));
        }
        let kinds: HashSet<_> = host
            .sheets
            .iter()
            .flat_map(|s| s.flow.nodes())
            .map(|n| n.kind.as_str())
            .chain(["Load LoRA (Model and CLIP)", "Reroute"])
            .collect();
        for kind in kinds {
            host.registry.register(kind, cards::render);
        }
        host
    }

    pub(super) fn switch(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        if index != self.active {
            self.sheet_mut().state.cancel();
            self.active = index;
            self.trace = Trace::default();
            self.notice = SharedString::default();
            cx.notify();
        }
    }

    pub(super) fn add_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let count = self
            .sheets
            .iter()
            .filter(|s| s.name.starts_with("Untitled Workflow"))
            .count();
        let name = format!("Untitled Workflow {}", count + 1);
        let flow = Document::try_new(Vec::new(), Vec::new()).expect("empty graph");
        self.sheets
            .push(Sheet::new(name, flow, self.pane_size(window), false));
        self.switch(self.sheets.len() - 1, window, cx);
    }

    // In a small pane the map and its caption can cover the camera center.
    fn card_center(&self, pane: Vec2) -> Vec2 {
        let center = pane * 0.5;
        let corner = pane - MAP_INSET - map_size(pane) - Vec2::new(0., 42.);
        if !self.minimap || center.x + 160. < corner.x || center.y + 152. < corner.y {
            center
        } else if corner.x >= corner.y - 68. {
            Vec2::new(corner.x * 0.5, center.y)
        } else {
            Vec2::new(center.x, (68. + corner.y) * 0.5)
        }
    }

    pub(super) fn add_node(&mut self, world: Vec2, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let pane = self.pane_size(window);
        let state = &self.sheet().state;
        let world = if world == state.world(pane * 0.5) {
            state.world(self.card_center(pane))
        } else {
            world
        };
        self.request(
            EditRequest {
                base: self.sheet().flow.revision(),
                edit: Edit::InsertAt {
                    position: world,
                    wire: None,
                },
            },
            window,
            cx,
        );
    }

    fn reconcile(&mut self, result: Result<(), FlowError>, cx: &mut Context<Self>) {
        if let Err(error) = result {
            self.notice = match error {
                FlowError::InvalidAttachment(_) => "No matching LoRA socket".into(),
                _ => format!("Edit declined: {error:?}").into(),
            };
            cx.notify();
            return;
        }
        let sheet = self.sheet_mut();
        sheet.state.reconcile(&sheet.flow);
        sheet
            .favorites
            .retain(|(id, _)| sheet.flow.node(*id).is_some());
        self.changed(cx);
    }

    pub(super) fn undo(&mut self, redo: bool, cx: &mut Context<Self>) {
        let sheet = self.sheet_mut();
        let changed = if redo {
            sheet.history.redo(&mut sheet.flow)
        } else {
            sheet.history.undo(&mut sheet.flow)
        };
        if changed {
            self.reconcile(Ok(()), cx);
        }
    }

    pub(super) fn fit(&mut self, window: &Window) {
        let pane = self.pane_size(window);
        let minimap = self.minimap;
        let sheet = self.sheet_mut();
        sheet.state.cancel();
        let mut frame = pane - Vec2::new(0., 136.);
        // Choose the clearer side of the map by the graph's aspect ratio, not
        // area: a wide chain often fits better above it than alongside it.
        if minimap {
            let Some(bounds) = sheet.state.bounds(&sheet.flow) else {
                return;
            };
            let size = bounds.size();
            let scale = |room: Vec2| ((room.x - 32.) / size.x).min((room.y - 32.) / size.y);
            let map = map_size(pane);
            let above = Vec2::new(frame.x, pane.y - 68. - MAP_INSET.y - map.y - 44.);
            let left = Vec2::new(frame.x - map.x - MAP_INSET.x, frame.y);
            frame = if scale(above) >= scale(left) {
                above
            } else {
                left
            };
        }
        if !sheet.flow.nodes().is_empty() && frame.x > 32. && frame.y > 32. {
            sheet.state.fit_view(&sheet.flow, frame, 16.);
            sheet.state.pan_by(Vec2::new(0., 68.));
        }
    }

    pub(super) fn zoom(&mut self, absolute: f32, window: &Window) {
        let center = self.pane_size(window) * 0.5;
        let state = &mut self.sheet_mut().state;
        state.cancel();
        state.zoom_at(center, absolute);
    }

    pub(super) fn reveal(&mut self, id: NodeId, window: &Window) {
        let center = self.card_center(self.pane_size(window));
        let sheet = self.sheet_mut();
        let Some(node) = sheet.flow.node(id) else {
            return;
        };
        sheet.state.select_nodes(&sheet.flow, [id]);
        let size = sheet.state.size(&sheet.flow, node);
        let zoom = sheet
            .state
            .zoom()
            .max(0.81)
            .min((center.x - 8.) * 2. / size.x)
            .min((center.y - 68.) * 2. / size.y);
        sheet.state.zoom_at(center, zoom);
        let at = sheet.state.position(&sheet.flow, node) + size * 0.5;
        sheet.state.pan_by(center - sheet.state.screen(at));
    }

    pub(super) fn running(&self) -> bool {
        self.trace.started.is_some()
    }

    pub(super) fn run(&mut self, cx: &mut Context<Self>) {
        if self.running() {
            self.trace.cancel();
        } else {
            self.trace = Trace::start(&self.sheet().flow, self.repeats, Instant::now());
        }
        self.notice = self.trace.notice(&self.sheet().flow);
        cx.notify();
    }

    pub(super) fn tick(&mut self, window: &mut Window, _: &mut Context<Self>) {
        if !self.running() {
            return;
        }
        if self.trace.advance(Instant::now()) {
            self.notice = self.trace.notice(&self.sheet().flow);
        }
        if self.running() {
            window.request_animation_frame();
        }
    }

    pub(super) fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.focus.is_focused(window) || event.is_held {
            return;
        }
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        let command = mods.control || mods.platform;
        match key {
            "escape" if self.sheet().state.active() => self.sheet_mut().state.cancel(),
            _ if self.sheet().state.active() => return,
            "escape" if self.running() => self.run(cx),
            "escape" => {
                self.sheet_mut().state.clear_selection();
                self.notice = SharedString::default();
            }
            "delete" | "backspace" => {
                let sheet = self.sheet();
                if let Some(request) = sheet.state.delete_selection(&sheet.flow) {
                    self.request(request, window, cx);
                }
            }
            "z" if command => self.undo(mods.shift, cx),
            "y" if command => self.undo(true, cx),
            "enter" if command => self.run(cx),
            "f" | "0" if !mods.modified() => self.fit(window),
            "a" if mods.shift && !command && !mods.alt => {
                let center = self.sheet().state.world(self.pane_size(window) * 0.5);
                self.add_node(center, window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }
}

impl FlowHost for Studio {
    type N = Card;
    type E = ();

    fn flow(&self) -> (&Document, &FlowState) {
        let sheet = self.sheet();
        (&sheet.flow, &sheet.state)
    }

    fn flow_mut(&mut self) -> (&Document, &mut FlowState) {
        let sheet = self.sheet_mut();
        (&sheet.flow, &mut sheet.state)
    }

    fn registry(&self) -> &NodeRegistry<Self> {
        &self.registry
    }
    fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }
    fn router(&self, edge: Option<&Edge<()>>) -> &dyn EdgeRouter {
        self.routes.router(edge, &self.route)
    }
    fn socket_color(&self, socket: Socket, _: &App) -> Hsla {
        graph::color(socket)
    }
    fn node_status(&self, id: NodeId) -> NodeStatus {
        self.trace.status(id)
    }
    fn wire_progress(&self, id: EdgeId) -> Option<f32> {
        self.trace.transfer(&self.sheet().flow, id)
    }

    fn appearance(&self, window: &Window) -> Option<FlowAppearance> {
        Some(FlowAppearance {
            pane: rgb(0x191919).into(),
            card: rgb(0x252728).into(),
            header: rgb(0x202222).into(),
            border: rgb(0x232425).into(),
            ink: rgb(0xc1c4c5).into(),
            accent: rgb(0x47a7f5).into(),
            grid: rgb(0x121212).into(),
            grid_pitch: self.grid.then_some(124.),
            wire_width: 3.5,
            socket_radius: 4.,
            title_dot: false,
            wire_midpoints: true,
            map_ink: rgb(0x29689b).into(),
            minimap: self
                .minimap
                .then(|| (map_size(self.pane_size(window)), MAP_INSET)),
        })
    }

    fn request(&mut self, request: EditRequest, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.pane_size(window);
        let result = self.sheet_mut().apply(request, pane, window, cx);
        self.reconcile(result, cx);
    }

    fn reroute(&mut self, edge: EdgeId, world: Vec2, _: &mut Window, cx: &mut Context<Self>) {
        let result = self.sheet_mut().split(edge, world);
        self.reconcile(result, cx);
    }

    fn context_menu(
        &mut self,
        target: MenuTarget,
        world: Vec2,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (flow, state) = self.flow_mut();
        self.notice = match target {
            MenuTarget::Pane => {
                state.clear_selection();
                "Double-click to add LoRA · Shift-drag to select".into()
            }
            MenuTarget::Node(id) => {
                state.select_nodes(flow, [id]);
                "Drag to move · Shift-click to group-select · Delete to remove".into()
            }
            MenuTarget::Edge(id) => {
                state.press(flow, Press::Edge(id), state.screen(world));
                "Double-click to split · Delete to disconnect".into()
            }
        };
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::{LAYER_TIME, Trace};
    use crate::{Card, Document};
    use gc_flow::{
        Connection, Edge, EdgeId, Edit, EditRequest, Endpoint, Handle, Node, NodeId, NodeShape,
        NodeStatus, Role, Socket, Vec2,
    };

    fn graph(rows: &[(u64, &[u64])]) -> Document {
        let mut edges = Vec::new();
        let nodes = rows
            .iter()
            .map(|&(id, inputs)| {
                let output = Handle {
                    socket: Socket(1),
                    single: false,
                    role: Role::Source,
                    key: 0,
                    offset: 0.5,
                };
                let mut handles = vec![output];
                for (index, &from) in inputs.iter().enumerate() {
                    let key = index as u32;
                    handles.push(Handle {
                        role: Role::Target,
                        single: true,
                        key,
                        ..output
                    });
                    edges.push(Edge {
                        id: EdgeId(edges.len() as u64 + 1),
                        connection: Connection {
                            source: Endpoint {
                                node: NodeId(from),
                                role: Role::Source,
                                key: 0,
                            },
                            target: Endpoint {
                                node: NodeId(id),
                                role: Role::Target,
                                key,
                            },
                        },
                        data: (),
                    });
                }
                Node {
                    id: NodeId(id),
                    shape: NodeShape::Card,
                    collapsed: false,
                    kind: "Test".into(),
                    parent: None,
                    min_size: Vec2::new(40., 30.),
                    position: Vec2::ZERO,
                    size: Vec2::new(120., 90.),
                    handles,
                    data: Card {
                        inputs: vec!["model"; inputs.len()],
                        outputs: vec!["out"],
                        fields: Vec::new(),
                    },
                }
            })
            .collect();
        Document::try_new(nodes, edges).unwrap()
    }

    #[test]
    fn rehearsal_waits_for_every_input_and_restarts_from_the_sources() {
        let flow = graph(&[(9, &[7, 3, 3]), (7, &[1]), (3, &[]), (1, &[])]);
        let now = Instant::now();
        let mut trace = Trace::start(&flow, 2, now);
        assert_eq!(trace.status(NodeId(3)), NodeStatus::Running);
        assert_eq!(trace.status(NodeId(1)), NodeStatus::Running);
        assert_eq!(trace.status(NodeId(7)), NodeStatus::Queued);
        trace.advance(now + LAYER_TIME / 2);
        assert_eq!(trace.transfer(&flow, EdgeId(2)), Some(0.5));
        assert_eq!(trace.transfer(&flow, EdgeId(1)), None);
        trace.advance(now + LAYER_TIME);
        assert_eq!(trace.status(NodeId(7)), NodeStatus::Running);
        assert_eq!(trace.status(NodeId(9)), NodeStatus::Queued);
        trace.advance(now + LAYER_TIME * 2);
        assert_eq!(trace.status(NodeId(9)), NodeStatus::Running);
        for step in 3..=6 {
            trace.advance(now + LAYER_TIME * step);
            if step == 3 {
                assert_eq!(trace.status(NodeId(1)), NodeStatus::Running);
                assert_eq!(trace.status(NodeId(9)), NodeStatus::Queued);
            }
        }
        assert_eq!(trace.status(NodeId(9)), NodeStatus::Succeeded);
        assert!(trace.started.is_none());
    }

    #[test]
    fn cancellation_stops_transfers_without_erasing_completed_layers() {
        let flow = graph(&[(1, &[]), (2, &[1]), (3, &[2])]);
        let now = Instant::now();
        let mut trace = Trace::start(&flow, 2, now);
        trace.advance(now + LAYER_TIME);
        trace.cancel();
        trace.advance(now + LAYER_TIME * 2);
        assert_eq!(trace.status(NodeId(1)), NodeStatus::Succeeded);
        assert_eq!(trace.status(NodeId(2)), NodeStatus::Cancelled);
        assert_eq!(trace.status(NodeId(3)), NodeStatus::Cancelled);
        assert_eq!(trace.transfer(&flow, EdgeId(2)), None);
    }

    #[test]
    fn rehearsal_blocks_cycles_and_detached_inputs_before_any_transfer() {
        let mut flow = graph(&[(5, &[6]), (6, &[5]), (2, &[])]);
        let trace = Trace::start(&flow, 1, Instant::now());
        assert_eq!(trace.status(NodeId(5)), NodeStatus::Failed);
        assert_eq!(trace.status(NodeId(2)), NodeStatus::Idle);
        assert_eq!(trace.transfer(&flow, EdgeId(1)), None);
        let request = EditRequest {
            base: flow.revision(),
            edit: Edit::Disconnect(EdgeId(2)),
        };
        flow.apply(request, None).unwrap();
        let trace = Trace::start(&flow, 1, Instant::now());
        assert_eq!(trace.status(NodeId(6)), NodeStatus::Failed);
        assert!(trace.notice(&flow).contains("model"));
        assert!(trace.started.is_none());
    }
}
