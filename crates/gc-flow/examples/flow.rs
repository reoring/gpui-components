//! `cargo run --locked -p gc-flow --example flow`
//! Drag a socket onto the grid to create and wire a matching node in one edit.
#![forbid(unsafe_code)]

#[path = "flow/catalog.rs"]
mod catalog;
#[path = "flow/picker.rs"]
mod picker;

use catalog::{BRANCH, CATALOG, Draft, LOG, NUMBER, TEXT};
use gc_flow::{
    Attachment, Connection, Edge, EdgeId, EdgeRouter, Edit, EditRequest, Endpoint, Flow, FlowHost,
    FlowState, Handle, History, Node, NodeId, NodeRegistry, Revision, Role, Route, Socket, Vec2,
    Wire, flow_element,
};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _,
    button::Button,
    h_flex,
    input::{InputEvent, InputState},
    v_flex,
};
use gpui_kit::{prelude::*, *};
use picker::Picker;

const TITLE: &str = "Flow — Branch & Log";
const HISTORY_LIMIT: usize = 100;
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

struct Example {
    flow: Document,
    registry: NodeRegistry<Self>,
    history: History<Option<Draft>, ()>,
    next_id: u64,
    picker: Option<Picker>,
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
        (&self.flow, &self.state)
    }
    fn flow_mut(&mut self) -> (&Document, &mut FlowState) {
        (&self.flow, &mut self.state)
    }
    fn registry(&self) -> &NodeRegistry<Self> {
        &self.registry
    }
    fn router(&self, _: Option<&Edge<()>>) -> &dyn EdgeRouter {
        &self.route
    }
    fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }
    fn pending_wire(&self) -> Option<(Wire, Vec2)> {
        self.picker.as_ref()?.pending_wire(self.flow.revision())
    }
    fn socket_color(&self, socket: Socket, cx: &App) -> Hsla {
        match socket {
            TEXT => cx.theme().chart_2,
            NUMBER => cx.theme().green,
            _ => cx.theme().primary,
        }
    }

    fn request(&mut self, request: EditRequest, window: &mut Window, cx: &mut Context<Self>) {
        let (edge, status): (_, SharedString) = match &request.edit {
            Edit::InsertAt { position, wire } => {
                self.open_picker(request.base, *position, *wire, window, cx);
                return;
            }
            Edit::Connect(_) | Edit::Reconnect { .. } | Edit::Disconnect(_) if self.locked => {
                self.status = "Connection declined by host".into();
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
                self.state.reconcile(&self.flow);
                status
            }
            Err(error) => format!("Declined: {error:?}").into(),
        };
        cx.notify();
    }
}

fn pane_size(window: &Window) -> Vec2 {
    let size = window.viewport_size();
    Vec2::new(f32::from(size.width) - 48., f32::from(size.height) - 112.)
}

#[derive(Clone, Copy)]
enum Action {
    Add,
    Remove,
    Undo,
    Redo,
    Fit,
    Zoom(f32),
    Route(Route),
    Lock,
    Reset,
}

impl Example {
    fn run(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        self.close_picker(window, cx);
        self.state.cancel();
        match action {
            Action::Add => self.open_picker(
                self.flow.revision(),
                self.state.world(pane_size(window) * 0.5),
                None,
                window,
                cx,
            ),
            Action::Remove => {
                if let Some(edit) = self.state.delete_selection(&self.flow) {
                    self.request(edit, window, cx)
                }
            }
            Action::Undo | Action::Redo => {
                let undo = matches!(action, Action::Undo);
                let changed = if undo {
                    self.history.undo(&mut self.flow)
                } else {
                    self.history.redo(&mut self.flow)
                };
                if changed {
                    self.state.reconcile(&self.flow);
                    self.status = if undo { "Undone" } else { "Redone" }.into();
                }
            }
            Action::Fit => self.state.fit_view(&self.flow, pane_size(window), 40.),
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
                self.flow = document(window, cx);
                self.history = History::new(HISTORY_LIMIT);
                self.state = FlowState::default();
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
        if key == "escape" && self.state.active() {
            self.state.cancel();
            self.status = "Cancelled".into();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if !self.focus.is_focused(window) || self.state.active() {
            return;
        }
        let mods = event.keystroke.modifiers;
        let action = match key {
            "delete" | "backspace" => Action::Remove,
            "z" if mods.control || mods.platform => {
                if mods.shift {
                    Action::Redo
                } else {
                    Action::Undo
                }
            }
            "y" if mods.control => Action::Redo,
            "a" if mods.shift => Action::Add,
            "escape" => {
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

impl Render for Example {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut tools = h_flex()
            .h(px(64.))
            .gap_1()
            .flex_shrink_0()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Flow"))
            .child(
                div()
                    .flex_1()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("  {:.0}%", self.state.zoom() * 100.)),
            );
        let has_selection =
            self.state.selected_edge().is_some() || !self.state.selection().is_empty();
        for (label, action) in [
            ("+ Add", Action::Add),
            ("Delete", Action::Remove),
            ("Undo", Action::Undo),
            ("Redo", Action::Redo),
            ("Straight", Action::Route(Route::Straight)),
            ("Bézier", Action::Route(Route::Bezier)),
            ("Step", Action::Route(Route::Step)),
            ("Smooth step", Action::Route(Route::SmoothStep)),
            ("Fit", Action::Fit),
            ("50%", Action::Zoom(0.5)),
            ("100%", Action::Zoom(1.)),
            ("200%", Action::Zoom(2.)),
            (if self.locked { "Unlock" } else { "Lock" }, Action::Lock),
            ("Reset", Action::Reset),
        ] {
            let disabled = match action {
                Action::Undo => !self.history.can_undo(),
                Action::Redo => !self.history.can_redo(),
                Action::Remove => !has_selection,
                _ => false,
            };
            let selected = matches!(action,Action::Route(r) if r==self.route)
                || matches!(action, Action::Lock) && self.locked;
            let button = Button::new(label)
                .label(label)
                .small()
                .disabled(disabled)
                .selected(selected)
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.run(action, window, cx)
                }));
            tools = tools.child(button);
        }
        let pane = flow_element(self, window, cx);
        let hint = if self.state.selected_edge().is_some() {
            "Drag either end to rewire  ·  Delete to disconnect"
        } else {
            "Drop a wire on the grid to add a node  ·  Shift + drag to select  ·  Esc to cancel"
        };
        let nodes = self.flow.nodes().len();
        let wires = self.flow.edges().len();
        let summary = format!(
            "{nodes} node{}  /  {wires} wire{}",
            if nodes == 1 { "" } else { "s" },
            if wires == 1 { "" } else { "s" }
        );
        v_flex()
            .size_full()
            .px(px(24.))
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(Self::key))
            .child(tools)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(pane)
                    .when(self.picker.is_some(), |pane| {
                        pane.child(self.picker_overlay(window, cx))
                    }),
            )
            .child(
                h_flex()
                    .h(px(48.))
                    .flex_shrink_0()
                    .gap_3()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(div().flex_1().truncate().child(hint))
                    .child(self.status.clone())
                    .child(summary),
            )
    }
}

fn main() {
    application().run(|cx| {
        gpui_kit::init(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1280.), px(704.)), cx)),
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
                        this.state.cancel();
                        this.picker = None;
                        cx.notify();
                    }
                })
                .detach();
                let mut registry = NodeRegistry::default();
                for spec in CATALOG {
                    registry.register(spec.name, spec.render);
                }
                Example {
                    registry,
                    route: Route::Bezier,
                    flow: document(window, cx),
                    history: History::new(HISTORY_LIMIT),
                    next_id: 3,
                    picker: None,
                    state: FlowState::default(),
                    focus,
                    locked: false,
                    status: "Ready".into(),
                }
            })
        })
        .expect("open flow");
        cx.activate(true);
    });
}
