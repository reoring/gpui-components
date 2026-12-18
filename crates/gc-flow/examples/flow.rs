//! `cargo run --locked -p gc-flow --example flow -- [path/to/flow.json]`
//! Save and Load use the given file or `flow.json` in the current directory.
//! Drag a socket onto the grid to create and wire a matching node in one edit.
//! Drop between convertible sockets to insert a converter and both wires in one edit.
//! Drag a library card onto the grid, then Run or press Ctrl/Cmd+Enter to trace the flow.
//! With canvas focus, F9 toggles the selected node's breakpoint and F10 steps one node.
//! Double-click a group or press Enter to open it. Escape restores its parent view.
#![forbid(unsafe_code)]

#[path = "flow/catalog.rs"]
mod catalog;
#[path = "flow/checks.rs"]
mod checks;
#[path = "flow/condition.rs"]
mod condition;
#[path = "flow/conversion.rs"]
mod conversion;
#[path = "flow/execution.rs"]
mod execution;
#[path = "flow/inspector.rs"]
mod inspector;
#[path = "flow/jobs.rs"]
mod jobs;
#[path = "flow/library.rs"]
mod library;
#[path = "flow/menu.rs"]
mod menu;
#[path = "flow/navigation.rs"]
mod navigation;
#[path = "flow/operations.rs"]
mod operations;
#[path = "flow/picker.rs"]
mod picker;
#[path = "flow/plugins.rs"]
mod plugins;
#[path = "flow/run_log.rs"]
mod run_log;
#[path = "flow/storage.rs"]
mod storage;
#[path = "flow/subflows.rs"]
mod subflows;
#[path = "flow/timeline.rs"]
mod timeline;

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use catalog::{BRANCH, Draft, LOG, NUMBER, TEXT};
use gc_flow::{
    Attachment, Change, Connection, DebugCommand, Edge, EdgeId, EdgeRouter, Edit, EditRequest,
    Endpoint, Flow, FlowHost, FlowState, Fragment, Handle, History, MenuTarget, Node, NodeId,
    NodeRegistry, NodeShape, NodeStatus, Press, Revision, Role, Route, RunPhase, Socket, Vec2,
    Viewport, Wire, flow_element,
};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{InputEvent, InputState},
    v_flex,
};
use gpui_kit::{prelude::*, *};
use picker::Picker;

const TITLE: &str = "Flow — Branch & Log";
const HISTORY_LIMIT: usize = 100;
const TRANSFER_DURATION: Duration = Duration::from_millis(800);
/// Includes the gutter between the pane and the inspector.
const RAIL_WIDTH: f32 = 292.;
type Document = Flow<Option<Draft>, ()>;

fn document(window: &mut Window, cx: &mut Context<Example>) -> Document {
    let branch = BRANCH.create(NodeId(1), Vec2::new(320., 220.), window, cx);
    let log = LOG.create(NodeId(2), Vec2::new(680., 158.), window, cx);
    let yes = Edge {
        id: EdgeId(1),
        connection: Connection {
            source: Endpoint {
                node: branch.id,
                role: Role::Source,
                key: 0,
            },
            target: Endpoint {
                node: log.id,
                role: Role::Target,
                key: 0,
            },
        },
        data: (),
    };
    Flow::try_new(vec![branch, log], vec![yes]).expect("valid sample flow")
}

#[derive(Default)]
struct RunClock {
    serial: u64,
    group: Option<(NodeId, SharedString)>,
    transfer_started: Option<Instant>,
    progress: f32,
    pausing: bool,
    summary: Option<SharedString>,
}

#[derive(Default)]
struct CachedLabel<K> {
    key: Option<K>,
    text: SharedString,
}

impl<K: Copy + PartialEq> CachedLabel<K> {
    fn get(&mut self, key: K, format: impl FnOnce(K) -> String) -> SharedString {
        if self.key != Some(key) {
            self.text = format(key).into();
            self.key = Some(key);
        }
        self.text.clone()
    }
}

struct Example {
    flow: Document,
    projection: gc_flow::Projection<Option<Draft>, ()>,
    navigation: navigation::Navigation,
    activity: navigation::GroupActivity,
    registry: NodeRegistry<Self>,
    history: History<Option<Draft>, ()>,
    file: storage::FileSlot,
    draft_revision: u64,
    branch: SharedString,
    branch_input: Entity<InputState>,
    library: library::Library,
    presets: library::Presets,
    templates: subflows::Templates,
    inspector_cache: inspector::InspectorCache,
    checks: checks::Checks,
    scene: gc_flow::Scene,
    engine: Box<dyn for<'a> gc_flow::ExecutionEngine<Option<Draft>, (), execution::Inputs<'a>>>,
    session: gc_flow::RunSession,
    timeline: timeline::Timeline,
    clock: RunClock,
    breakpoints: HashSet<NodeId>,
    zoom_label: CachedLabel<f32>,
    counts_label: CachedLabel<(usize, usize)>,
    paste_count: u32,
    next_id: u64,
    picker: Option<Picker>,
    menu: Option<menu::OpenMenu>,
    route: Route,
    state: FlowState,
    focus: FocusHandle,
    locked: bool,
    status: SharedString,
}

impl FlowHost for Example {
    type N = Option<Draft>;
    type E = ();

    fn flow(&self) -> (&Document, &FlowState) {
        (self.visible(), &self.state)
    }
    fn flow_mut(&mut self) -> (&Document, &mut FlowState) {
        (self.projection.view(&self.flow), &mut self.state)
    }
    fn composite(&self, id: NodeId) -> bool {
        self.projection.is_composite(id)
    }
    fn can_enter(&self, id: NodeId) -> bool {
        self.visible().node(id).is_some()
            && self
                .flow
                .node(id)
                .is_some_and(|n| n.shape == NodeShape::Group)
    }
    fn enter_group(&mut self, id: NodeId, window: &mut Window, cx: &mut Context<Self>) {
        self.run(Action::EnterGroup(id), window, cx);
    }
    fn port_label(&self, ep: Endpoint) -> Option<SharedString> {
        let leaf = self.projection.resolve(ep);
        let node = self.flow.node(leaf.node)?;
        let key = leaf.key;
        let label = match leaf.role {
            Role::Source if node.kind == BRANCH.name => {
                format!(
                    "{} #{} · {}",
                    node.kind, node.id.0, BRANCH.labels[key as usize]
                )
            }
            Role::Source => format!("{} #{} · Out {key}", node.kind, node.id.0),
            Role::Target => format!("{} #{} · In {key}", node.kind, node.id.0),
        };
        Some(label.into())
    }
    fn registry(&self) -> &NodeRegistry<Self> {
        &self.registry
    }
    fn router(&self, _: Option<&Edge<()>>) -> &dyn EdgeRouter {
        &self.route
    }
    fn scene(&self) -> Option<&gc_flow::Scene> {
        (self.scene.matches(self.visible().revision(), self.route)
            && !self.state.geometry_preview())
        .then_some(&self.scene)
    }
    fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }
    fn reroute(&mut self, edge: EdgeId, world: Vec2, _: &mut Window, cx: &mut Context<Self>) {
        self.status = message(self.split(edge, world));
        cx.notify();
    }
    fn context_menu(
        &mut self,
        target: MenuTarget,
        world: Vec2,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_menu(target, world, window, cx);
    }
    fn has_breakpoint(&self, id: NodeId) -> bool {
        self.breakpoints.contains(&id)
    }
    fn node_status(&self, id: NodeId) -> NodeStatus {
        self.trace().map_or(NodeStatus::Idle, |run| {
            if self.composite(id) {
                self.activity.status(id)
            } else {
                run.status(id)
            }
        })
    }
    fn wire_progress(&self, id: EdgeId) -> Option<f32> {
        let run = self.trace()?;
        (run.phase() == RunPhase::Transferring && run.transferring(id))
            .then_some(self.clock.progress)
    }
    fn pending_wire(&self) -> Option<(Wire, Vec2)> {
        let (mut wire, position) = self.picker.as_ref()?.pending_wire(self.flow.revision())?;
        wire.fixed = self.projection.project_endpoint(wire.fixed)?;
        Some((wire, position))
    }
    fn socket_color(&self, socket: Socket, cx: &App) -> Hsla {
        match socket {
            TEXT => cx.theme().chart_2,
            NUMBER => cx.theme().green,
            _ => cx.theme().primary,
        }
    }

    fn request(&mut self, request: EditRequest, window: &mut Window, cx: &mut Context<Self>) {
        let request = match self.projection.translate(&self.flow, request) {
            Ok(request) => request,
            Err(error) => {
                self.status = format!("Declined: {error:?}").into();
                cx.notify();
                return;
            }
        };
        let (edge, status): (_, SharedString) = match &request.edit {
            Edit::InsertAt { position, wire } => {
                self.open_picker(request.base, *position, *wire, window, cx);
                return;
            }
            Edit::Connect(_)
            | Edit::Convert { .. }
            | Edit::Reconnect { .. }
            | Edit::Disconnect(_)
                if self.locked =>
            {
                self.status = "Connection declined by host".into();
                cx.notify();
                return;
            }
            Edit::Convert { connection, edge } => {
                self.status = match self.convert(*connection, *edge, window, cx) {
                    Ok(kind) => format!("Connected through {kind} converter").into(),
                    Err(error) => error.into(),
                };
                cx.notify();
                return;
            }
            Edit::Connect(_) if self.next_id == u64::MAX => {
                self.status = "No free identifiers".into();
                cx.notify();
                return;
            }
            Edit::Connect(_) => (Some((EdgeId(self.next_id), ())), "Connected".into()),
            Edit::Reconnect { .. } => (None, "Reconnected".into()),
            Edit::Disconnect(_) => (None, "Wire removed".into()),
            Edit::Move(moves) => (
                None,
                if moves.len() == 1 {
                    "Node moved".into()
                } else {
                    format!("Moved {} nodes", moves.len()).into()
                },
            ),
            Edit::Collapse { node, collapsed } => {
                let group = self
                    .flow
                    .node(*node)
                    .is_some_and(|n| n.shape == NodeShape::Group);
                let label = match (group, *collapsed) {
                    (true, true) => "Group collapsed",
                    (true, false) => "Group expanded",
                    (false, true) => "Card collapsed",
                    (false, false) => "Card expanded",
                };
                (None, label.into())
            }
            Edit::Resize { size, .. } => (
                None,
                format!("Resized to {:.0} × {:.0}", size.x, size.y).into(),
            ),
            Edit::Delete(_) => (None, "Deleted selection".into()),
        };
        self.status = match self.history.apply(&mut self.flow, request, edge) {
            Ok(()) => {
                if edge.is_some() {
                    self.next_id += 1;
                }
                self.reconcile_edit();
                status
            }
            Err(error) => format!("Declined: {error:?}").into(),
        };
        cx.notify();
    }
}

fn message(result: Result<&'static str, String>) -> SharedString {
    match result {
        Ok(text) => text.into(),
        Err(error) => error.into(),
    }
}

fn status_color(status: NodeStatus, cx: &App) -> Hsla {
    match status {
        NodeStatus::Idle | NodeStatus::Queued | NodeStatus::Skipped => cx.theme().muted_foreground,
        NodeStatus::Running => cx.theme().info,
        NodeStatus::Succeeded => cx.theme().success,
        NodeStatus::Failed => cx.theme().danger,
        NodeStatus::Paused | NodeStatus::Retrying | NodeStatus::Cancelled => cx.theme().warning,
    }
}

fn pane_size(window: &Window) -> Vec2 {
    let size = window.viewport_size();
    Vec2::new(
        f32::from(size.width) - 48. - library::WIDTH - RAIL_WIDTH,
        f32::from(size.height) - 112.,
    )
}

#[derive(Clone, Copy)]
enum Action {
    Run,
    RunGroup(NodeId),
    SaveGroup(NodeId),
    InsertGroup(usize),
    EnterGroup(NodeId),
    Back,
    SavePreset(NodeId),
    InsertPreset(u64),
    Restart,
    Stop,
    Pause,
    Continue,
    Step,
    Breakpoint(NodeId),
    Signal,
    Add,
    Fold(NodeId),
    Layout,
    Remove,
    Reroute,
    Group,
    Ungroup,
    Copy,
    Paste,
    Save,
    Load,
    Undo,
    Redo,
    Fit,
    Zoom(f32),
    Route(Route),
    Lock,
    Reset,
}

impl Example {
    fn reconcile_edit(&mut self) {
        self.refresh_projection();
        self.breakpoints.retain(|&id| self.flow.node(id).is_some());
        self.session
            .reconcile(self.flow.revision(), self.draft_revision);
    }

    fn replace_document(&mut self, flow: Document, next_id: u64) {
        self.flow = flow;
        self.next_id = next_id;
        self.paste_count = 0;
        self.history = History::new(HISTORY_LIMIT);
        self.checks = checks::Checks::default();
        self.state = FlowState::default();
        self.navigation = navigation::Navigation::default();
        self.refresh_projection();
        self.breakpoints.clear();
        self.session
            .reconcile(self.flow.revision(), self.draft_revision);
    }

    fn breakpoint_target(&self) -> Option<NodeId> {
        let selection = self.state.selection();
        if selection.len() != 1 {
            return None;
        }
        let &id = selection.iter().next()?;
        (!self.disabled(Action::Breakpoint(id))).then_some(id)
    }

    fn trace(&self) -> Option<&dyn gc_flow::ExecutionRun> {
        self.session
            .current(self.flow.revision(), self.draft_revision)
    }

    fn run_phase(&self) -> RunPhase {
        self.trace().map_or(RunPhase::Finished, |run| run.phase())
    }

    fn signal_pending(&self) -> bool {
        self.trace().is_some_and(|run| run.awaiting_signal())
    }

    fn start_run(&mut self, group: Option<NodeId>, step: bool, cx: &App) {
        let scope = match group.map(|id| self.flow.subflow(id)).transpose() {
            Ok(scope) => scope,
            Err(error) => {
                self.status = format!("Cannot run group: {error:?}").into();
                return;
            }
        };
        self.timeline.begin(
            &self.flow,
            self.draft_revision,
            &self.branch,
            scope.as_ref(),
        );
        self.session.start(
            self.engine.as_ref(),
            &self.flow,
            &execution::Inputs {
                cx,
                branch: &self.branch,
                breakpoints: &self.breakpoints,
                scope: scope.as_ref(),
                step,
            },
            self.draft_revision,
        );
        self.clock = RunClock {
            serial: self.clock.serial + 1,
            group: group.map(|id| (id, format!("Group #{} ·", id.0).into())),
            pausing: step,
            ..Default::default()
        };
        // An empty or cyclic document can finish before the first frame.
        if self.run_phase() == RunPhase::Finished {
            self.sync_run();
        }
    }

    fn sync_run(&mut self) {
        let run = self
            .session
            .current(self.flow.revision(), self.draft_revision);
        self.timeline.sync(run);
        if let Some(run) = run {
            self.activity.sync(self.clock.serial, run);
        } else {
            self.clock.group = None;
        }
        let summary = run.map(|run| run.summary());
        if self.clock.summary.as_deref() != summary {
            self.clock.summary = summary.map(|text| text.to_owned().into());
        }
    }

    fn control(&mut self, command: DebugCommand) {
        if self
            .session
            .control(self.flow.revision(), self.draft_revision, command)
            && matches!(command, DebugCommand::Pause | DebugCommand::Step)
        {
            self.clock.pausing = true;
        }
    }

    fn update_run(&mut self, window: &Window) -> RunPhase {
        let revision = self.flow.revision();
        self.session.reconcile(revision, self.draft_revision);
        let mut phase = self.run_phase();
        let advance = match phase {
            RunPhase::Computing => true,
            RunPhase::Transferring => {
                // A synchronous engine can already be transferring when it starts.
                let now = Instant::now();
                let elapsed = now - *self.clock.transfer_started.get_or_insert(now);
                self.clock.progress = elapsed.div_duration_f32(TRANSFER_DURATION);
                elapsed >= TRANSFER_DURATION
            }
            RunPhase::Paused | RunPhase::Finished => false,
        };
        if advance {
            self.session.advance(revision, self.draft_revision);
            phase = self.run_phase();
            // Each new transfer gets its own full interval, even after a delayed frame.
            self.clock.transfer_started = (phase == RunPhase::Transferring).then(Instant::now);
            self.clock.progress = 0.;
        }
        self.sync_run();
        if matches!(phase, RunPhase::Computing | RunPhase::Transferring) {
            window.request_animation_frame();
        } else {
            self.clock.transfer_started = None;
            self.clock.pausing = false;
        }
        phase
    }

    fn run(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        self.run_at(action, None, window, cx);
    }

    fn dismiss_overlays(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.close_picker(window, cx);
        self.state.cancel();
    }

    fn run_at(
        &mut self,
        action: Action,
        world: Option<Vec2>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled(action) {
            if matches!(action, Action::RunGroup(_) | Action::SaveGroup(_))
                && self.run_phase() == RunPhase::Finished
            {
                self.status = "Select a group with executable nodes".into();
                cx.notify();
            }
            return;
        }
        self.dismiss_overlays(window, cx);
        match action {
            Action::EnterGroup(id) => self.open_group(id, window),
            Action::Back => self.back(),
            Action::SavePreset(id) => self.status = message(self.save_preset(id, cx)),
            Action::InsertPreset(key) => self.status = message(self.insert_preset(key, window, cx)),
            Action::Run => self.start_run(self.scope(), false, cx),
            Action::RunGroup(id) => self.start_run(Some(id), false, cx),
            Action::SaveGroup(id) => self.status = message(self.save_group(id, cx)),
            Action::InsertGroup(index) => {
                self.status = message(self.insert_group(index, window, cx))
            }
            Action::Restart => {
                let group = self.clock.group.as_ref().map(|(id, _)| *id);
                self.start_run(group, false, cx);
            }
            Action::Stop => {
                self.session.stop();
                // Preserve cancellation even if another command replaces the run before paint.
                self.sync_run();
            }
            Action::Pause => self.control(DebugCommand::Pause),
            Action::Continue => self.control(DebugCommand::Continue),
            Action::Step if self.run_phase() == RunPhase::Paused => {
                self.control(DebugCommand::Step)
            }
            Action::Step => self.start_run(self.scope(), true, cx),
            Action::Signal => self.control(DebugCommand::Signal),
            Action::Breakpoint(id) => {
                let enabled = !self.breakpoints.remove(&id);
                if enabled {
                    self.breakpoints.insert(id);
                }
                self.control(DebugCommand::Breakpoint(id, enabled));
            }
            Action::Fold(node) => {
                if let Some(card) = self.flow.node(node) {
                    let edit = Edit::Collapse {
                        node,
                        collapsed: !card.collapsed,
                    };
                    self.request(
                        EditRequest {
                            base: self.flow.revision(),
                            edit,
                        },
                        window,
                        cx,
                    );
                }
            }
            Action::Layout => {
                self.status = message(self.arrange(window));
            }
            Action::Add => self.open_picker(
                self.flow.revision(),
                world.unwrap_or_else(|| self.state.world(pane_size(window) * 0.5)),
                None,
                window,
                cx,
            ),
            Action::Remove => {
                if let Some(edit) = self.state.delete_selection(self.visible()) {
                    self.request(edit, window, cx)
                }
            }
            Action::Reroute => {
                self.status = message(match (self.state.selected_edge(), world) {
                    (Some(edge), Some(at)) => self.split(edge, at),
                    _ => self.split_selected(),
                });
            }
            Action::Group => self.status = message(self.group()),
            Action::Ungroup => self.status = message(self.ungroup()),
            Action::Copy => self.status = message(self.copy(cx)),
            Action::Paste => self.status = message(self.paste(world, window, cx)),
            Action::Save | Action::Load => {
                self.file_action(matches!(action, Action::Save), window, cx)
            }
            Action::Undo | Action::Redo => {
                let undo = matches!(action, Action::Undo);
                let changed = if undo {
                    self.history.undo(&mut self.flow)
                } else {
                    self.history.redo(&mut self.flow)
                };
                if changed {
                    self.reconcile_edit();
                    self.status = if undo { "Undone" } else { "Redone" }.into();
                }
            }
            Action::Fit => self.fit(window),
            Action::Zoom(z) => self.state.zoom_at(pane_size(window) * 0.5, z),
            Action::Route(route) => self.route = route,
            Action::Lock => {
                self.locked = !self.locked;
                self.status = if self.locked {
                    "Connections locked"
                } else {
                    "Ready"
                }
                .into();
            }
            Action::Reset => {
                self.replace_document(document(window, cx), 3);
                self.locked = false;
                self.status = "Ready".into();
            }
        }
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        if self.picker.is_some() {
            return self.picker_key(key, window, cx);
        }
        if self.menu.is_some() {
            return;
        }
        if key == "escape" && cx.stop_active_drag(window) {
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.state.active() {
            self.state.cancel();
            self.status = "Cancelled".into();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if !self.focus.is_focused(window) || self.state.active() || cx.has_active_drag() {
            return;
        }
        let mods = event.keystroke.modifiers;
        // Fn may be required to produce a function key on a laptop.
        let plain_key =
            !event.is_held && !(mods.control || mods.platform || mods.alt || mods.shift);
        let action = match key {
            "enter" if (mods.control || mods.platform) && !event.is_held => {
                if self.run_phase() == RunPhase::Finished {
                    Action::Run
                } else {
                    Action::Stop
                }
            }
            "enter" if plain_key => {
                let Some(id) = self.selected_group() else {
                    return;
                };
                Action::EnterGroup(id)
            }
            "escape" if plain_key && self.scope().is_some() => Action::Back,
            "f9" if plain_key => {
                let Some(id) = self.breakpoint_target() else {
                    return;
                };
                Action::Breakpoint(id)
            }
            "f10" if plain_key => Action::Step,
            "delete" | "backspace" => Action::Remove,
            "z" if mods.control || mods.platform => {
                if mods.shift {
                    Action::Redo
                } else {
                    Action::Undo
                }
            }
            "y" if mods.control => Action::Redo,
            "g" if mods.control || mods.platform => {
                if mods.shift {
                    Action::Ungroup
                } else {
                    Action::Group
                }
            }
            "v" if mods.control || mods.platform => Action::Paste,
            "s" if mods.control || mods.platform => Action::Save,
            "o" if mods.control || mods.platform => Action::Load,
            "a" if mods.shift => Action::Add,
            "l" if !mods.modified() => Action::Layout,
            "escape" if plain_key => {
                self.state.clear_selection();
                cx.stop_propagation();
                cx.notify();
                return;
            }
            _ => return,
        };
        self.run(action, window, cx);
        cx.stop_propagation();
    }
}

impl Example {
    fn disabled(&self, action: Action) -> bool {
        match action {
            Action::EnterGroup(id) => !self.can_enter(id),
            Action::Back => self.scope().is_none(),
            Action::SavePreset(id) => {
                self.visible().node(id).is_none()
                    || self
                        .flow
                        .node(id)
                        .is_none_or(|n| n.shape != NodeShape::Card)
            }
            Action::InsertPreset(key) => !self.presets.contains(key),
            Action::Run => self.run_phase() != RunPhase::Finished || self.activity.empty_scope(),
            Action::RunGroup(id) => {
                self.run_phase() != RunPhase::Finished
                    || !self.inspector_cache.runnable(&self.flow, id)
            }
            Action::SaveGroup(id) => !self.inspector_cache.runnable(&self.flow, id),
            Action::InsertGroup(index) => index >= self.templates.len(),
            Action::Restart => self.run_phase() != RunPhase::Paused,
            Action::Step => match self.run_phase() {
                RunPhase::Paused => false,
                RunPhase::Finished => self.activity.empty_scope(),
                RunPhase::Computing | RunPhase::Transferring => true,
            },
            Action::Stop => self.run_phase() == RunPhase::Finished,
            Action::Pause => {
                self.clock.pausing
                    || !matches!(
                        self.run_phase(),
                        RunPhase::Computing | RunPhase::Transferring
                    )
            }
            Action::Continue => self.run_phase() != RunPhase::Paused,
            Action::Breakpoint(id) => self
                .flow
                .node(id)
                .is_none_or(|node| node.shape == NodeShape::Group),
            Action::Signal => !self.signal_pending(),
            Action::Undo => !self.history.can_undo(),
            Action::Redo => !self.history.can_redo(),
            Action::Remove => {
                if self.state.selected_edge().is_some() {
                    self.locked
                } else {
                    self.state.selection().is_empty()
                }
            }
            Action::Copy => self.state.selection().is_empty(),
            Action::Group => self.state.selection().len() < 2,
            Action::Ungroup => self.selected_group().is_none(),
            Action::Reroute => self.locked || self.state.selected_edge().is_none(),
            Action::Save | Action::Load => self.file.busy,
            Action::Layout => self
                .visible()
                .nodes()
                .iter()
                .filter(|n| n.parent.is_none())
                .nth(1)
                .is_none(),
            _ => false,
        }
    }

    fn debug_button(&self, label: &'static str, action: Action, cx: &mut Context<Self>) -> Button {
        let base = (
            self.visible().revision(),
            self.draft_revision,
            self.clock.serial,
        );
        Button::new(label)
            .small()
            .label(label)
            .disabled(self.disabled(action))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                if base
                    == (
                        this.visible().revision(),
                        this.draft_revision,
                        this.clock.serial,
                    )
                {
                    this.run(action, window, cx);
                }
            }))
    }

    fn run_controls(&self, phase: RunPhase, cx: &mut Context<Self>) -> Div {
        let paused = phase == RunPhase::Paused;
        let run = if phase == RunPhase::Finished {
            self.debug_button("Run", Action::Run, cx).primary()
        } else {
            self.debug_button("Stop", Action::Stop, cx).danger()
        };
        let pause = if paused {
            self.debug_button("Continue", Action::Continue, cx)
                .primary()
                .tooltip("Resume from the paused node")
        } else {
            let label = if self.clock.pausing {
                "Pausing…"
            } else {
                "Pause"
            };
            self.debug_button(label, Action::Pause, cx)
                .tooltip("Pause after the current batch")
        };
        let run_tip = if phase != RunPhase::Finished {
            "Stop the current run (Ctrl/Cmd+Enter)"
        } else if self.scope().is_some() {
            "Run this group and its upstream inputs (Ctrl/Cmd+Enter)"
        } else {
            "Run the flow (Ctrl/Cmd+Enter)"
        };
        h_flex()
            .flex_shrink_0()
            .gap_1()
            .child(run.w(px(60.)).tooltip(run_tip))
            .child(pause.w(px(94.)))
            .child(
                self.debug_button("Step  F10", Action::Step, cx)
                    .tooltip("Execute one ready node (F10)"),
            )
            .when(self.signal_pending(), |row| {
                row.child(
                    self.debug_button("Send signal", Action::Signal, cx)
                        .tooltip("Release Signal nodes for this run"),
                )
            })
            .when(paused, |row| {
                let (label, tip) = if self.clock.group.is_some() {
                    ("Restart group", "Restart this group and its inputs")
                } else {
                    ("Run", "Restart the flow from the beginning")
                };
                row.child(self.debug_button(label, Action::Restart, cx).tooltip(tip))
            })
    }

    fn tools(&self, items: &[(&'static str, Action)], cx: &mut Context<Self>) -> Div {
        let base = self.visible().revision();
        let mut row = h_flex().gap_1().flex_shrink_0();
        for &(label, action) in items {
            let disabled = self.disabled(action);
            let selected = matches!(action,Action::Route(r) if r==self.route)
                || matches!(action, Action::Lock) && self.locked;
            row = row.child(
                Button::new(label)
                    .label(label)
                    .small()
                    .disabled(disabled)
                    .selected(selected)
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        if this.visible().revision() == base {
                            this.run(action, window, cx);
                        }
                    })),
            );
        }
        row
    }
}

impl Render for Example {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.state
            .set_conversion_policy(|from, to| plugins::registry().converter(from, to).is_some());
        self.refresh_checks(cx);
        self.scene
            .prepare(self.projection.view(&self.flow), self.route);
        let phase = self.update_run(window);
        let run_controls = self.run_controls(phase, cx);
        let target = self.breakpoint_target();
        let revision = self.visible().revision();
        let breakpoint = Button::new("toggle-breakpoint")
            .small()
            .label("Breakpoint  F9")
            .tooltip("Toggle a breakpoint on the selected node (F9)")
            .disabled(target.is_none())
            .selected(target.is_some_and(|id| self.has_breakpoint(id)))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                if let Some(id) = target
                    && revision == this.visible().revision()
                    && target == this.breakpoint_target()
                {
                    this.run(Action::Breakpoint(id), window, cx);
                }
            }));
        let actions = self.tools(
            &[
                ("+ Add", Action::Add),
                ("Delete", Action::Remove),
                ("Undo", Action::Undo),
                ("Redo", Action::Redo),
                ("Copy", Action::Copy),
                ("Paste", Action::Paste),
                ("Group", Action::Group),
                ("Ungroup", Action::Ungroup),
                ("Reroute", Action::Reroute),
                ("Auto layout", Action::Layout),
            ],
            cx,
        );
        let files = self.tools(
            &[
                ("Save JSON", Action::Save),
                ("Load JSON", Action::Load),
                (if self.locked { "Unlock" } else { "Lock" }, Action::Lock),
                ("Reset", Action::Reset),
            ],
            cx,
        );
        let routes = self.tools(
            &[
                ("Straight", Action::Route(Route::Straight)),
                ("Bézier", Action::Route(Route::Bezier)),
                ("Step", Action::Route(Route::Step)),
                ("Smooth step", Action::Route(Route::SmoothStep)),
            ],
            cx,
        );
        let zoom = self.tools(
            &[
                ("Fit", Action::Fit),
                ("50%", Action::Zoom(0.5)),
                ("100%", Action::Zoom(1.)),
                ("200%", Action::Zoom(2.)),
            ],
            cx,
        );
        let tools = h_flex()
            .h(px(64.))
            .gap_3()
            .flex_shrink_0()
            .child(if self.scope().is_some() {
                self.debug_button("Back", Action::Back, cx)
                    .tooltip("Restore the parent view (Esc)")
                    .into_any_element()
            } else {
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Flow")
                    .into_any_element()
            })
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(
                        self.zoom_label
                            .get(self.state.zoom(), |zoom| format!("{:.0}%", zoom * 100.)),
                    ),
            )
            .child(actions)
            .child(breakpoint)
            .child(self.checks_button(cx))
            .child(self.breadcrumbs(cx))
            .child(files);
        let pane = flow_element(self, window, cx);
        let pane = self.drop_zone(pane.into_any_element(), cx);
        let pane = div()
            .relative()
            .h_full()
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .child(pane)
            .when(self.picker.is_some(), |pane| {
                pane.child(self.picker_overlay(window, cx))
            });
        let rail = v_flex()
            .flex_none()
            .w(px(RAIL_WIDTH))
            .pl(px(12.))
            .h_full()
            .gap(px(10.))
            .child(self.inspector(cx))
            .child(if self.checks.open {
                self.checks_panel(cx)
            } else {
                self.run_log(cx)
            });
        let hint = if self.state.selected_edge().is_some() {
            "Double-click wire to reroute"
        } else if self.selected_group().is_some() {
            "Double-click or Enter to open  ·  Ctrl+Shift+G to ungroup"
        } else if self.state.selection().len() >= 2 {
            "Ctrl+G to group"
        } else if self.scope().is_some() {
            "Run this group and its inputs  ·  Esc to go back"
        } else {
            "Right-click for actions  ·  L to arrange"
        };
        let counts = (self.visible().nodes().len(), self.visible().edges().len());
        let summary = self.counts_label.get(counts, |(nodes, wires)| {
            format!(
                "{nodes} node{}  /  {wires} wire{}",
                if nodes == 1 { "" } else { "s" },
                if wires == 1 { "" } else { "s" }
            )
        });
        v_flex()
            .size_full()
            .px(px(24.))
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::key))
            .capture_action(
                cx.listener(|this, _: &gpui_kit::base::input::Copy, window, cx| {
                    if this.focus.is_focused(window)
                        && this.picker.is_none()
                        && !this.state.active()
                    {
                        this.run(Action::Copy, window, cx);
                        cx.stop_propagation();
                    }
                }),
            )
            .children(self.menu.as_ref().map(|menu| menu.overlay(window)))
            .child(tools)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.sidebar(cx))
                    .child(pane)
                    .child(rail),
            )
            .child(
                h_flex()
                    .h(px(48.))
                    .flex_shrink_0()
                    .gap_3()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(routes)
                    .child(run_controls)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .line_height(px(20.))
                            .children(self.clock.summary.clone().map(|summary| {
                                h_flex()
                                    .gap_1()
                                    .min_w_0()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(cx.theme().foreground)
                                    .children(self.clock.group.as_ref().map(|(_, label)| {
                                        div().flex_shrink_0().child(label.clone())
                                    }))
                                    .child(div().min_w_0().truncate().child(summary))
                            }))
                            .child(
                                h_flex()
                                    .gap_3()
                                    .child(div().flex_1().min_w_0().truncate().child(
                                        if self.status == "Ready" {
                                            SharedString::from(hint)
                                        } else {
                                            self.status.clone()
                                        },
                                    ))
                                    .child(summary),
                            ),
                    )
                    .child(zoom),
            )
    }
}

fn main() {
    let app = application().with_assets(gpui_kit::assets::AllAssets);
    app.run(|cx| {
        gpui_kit::init(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1536.), px(840.)), cx)),
            titlebar: Some(TitlebarOptions {
                title: Some(TITLE.into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        gpui_kit::open_window(options, cx, |window, cx| {
            window.set_window_title(TITLE);
            cx.new(|cx: &mut Context<Example>| {
                let focus = cx.focus_handle();
                window.focus(&focus, cx);
                cx.observe_window_activation(window, |this, window, cx| {
                    if !window.is_window_active() {
                        cx.stop_active_drag(window);
                        this.state.cancel();
                        this.picker = None;
                        this.menu = None;
                        cx.notify();
                    }
                })
                .detach();
                let mut registry = NodeRegistry::default();
                for spec in catalog::specs() {
                    registry.register(spec.name, spec.render);
                }
                let branch = SharedString::from("main");
                let branch_input =
                    cx.new(|cx| InputState::new(window, cx).default_value(branch.clone()));
                cx.subscribe(&branch_input, |host, input, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        host.branch = input.read(cx).value();
                        host.draft_revision += 1;
                        cx.notify();
                    }
                })
                .detach();
                cx.on_focus(&branch_input.focus_handle(cx), window, |host, _, cx| {
                    if host.picker.take().is_some() {
                        cx.notify();
                    }
                })
                .detach();
                let mut editor = Example {
                    registry,
                    projection: Default::default(),
                    navigation: Default::default(),
                    activity: Default::default(),
                    presets: Default::default(),
                    route: Route::Bezier,
                    clock: RunClock::default(),
                    breakpoints: HashSet::new(),
                    zoom_label: CachedLabel::default(),
                    counts_label: CachedLabel::default(),
                    flow: document(window, cx),
                    branch,
                    branch_input,
                    library: library::Library::new(window, cx),
                    templates: subflows::Templates::default(),
                    inspector_cache: Default::default(),
                    checks: Default::default(),
                    scene: gc_flow::Scene::default(),
                    engine: Box::new(execution::LocalEngine),
                    session: gc_flow::RunSession::default(),
                    timeline: timeline::Timeline::default(),
                    history: History::new(HISTORY_LIMIT),
                    file: storage::FileSlot::new(
                        std::env::args_os()
                            .nth(1)
                            .map(Into::into)
                            .unwrap_or_else(|| "flow.json".into()),
                    ),
                    draft_revision: 0,
                    paste_count: 0,
                    next_id: 3,
                    picker: None,
                    menu: None,
                    state: FlowState::default(),
                    focus,
                    locked: false,
                    status: "Ready".into(),
                };
                editor.refresh_projection();
                editor
            })
        })
        .expect("open flow");
        cx.activate(true);
    });
}
