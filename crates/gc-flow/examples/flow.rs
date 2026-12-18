//! `cargo run --locked -p gc-flow --example flow`
//! Drag No to Log. Turn on the lock to see the host decline a valid request.
#![forbid(unsafe_code)]

use gc_flow::{
    Connection, Edge, EdgeId, EdgeRouter, Edit, EditRequest, Endpoint, Flow, FlowHost, FlowState,
    Handle, Node, NodeContent, NodeId, NodeRegistry, NodeView, Role, Route, Vec2, flow_element,
};
use gpui_kit::component::{
    ActiveTheme as _, Selectable as _, Sizable as _,
    button::Button,
    h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::{prelude::*, *};

const BRANCH: NodeId = NodeId(1);
const LOG: NodeId = NodeId(2);
const TITLE: &str = "Flow — Branch & Log";

fn document() -> Flow<(), ()> {
    let size = Vec2::new(232., 170.);
    let branch = Node {
        id: BRANCH,
        kind: "branch".into(),
        parent: None,
        min_size: Vec2::new(172., 168.),
        position: Vec2::new(320., 220.),
        size,
        handles: vec![
            Handle {
                role: Role::Source,
                key: 0,
                offset: 0.62,
            },
            Handle {
                role: Role::Source,
                key: 1,
                offset: 0.84,
            },
        ],
        data: (),
    };
    let log = Node {
        id: LOG,
        kind: "log".into(),
        parent: None,
        min_size: Vec2::new(140., 128.),
        position: Vec2::new(680., 158.),
        size,
        handles: vec![Handle {
            role: Role::Target,
            key: 0,
            offset: 0.5,
        }],
        data: (),
    };
    let yes = Edge {
        id: EdgeId(1),
        connection: Connection {
            source: Endpoint {
                node: BRANCH,
                role: Role::Source,
                key: 0,
            },
            target: Endpoint {
                node: LOG,
                role: Role::Target,
                key: 0,
            },
        },
        data: (),
    };
    Flow::try_new(vec![branch, log], vec![yes]).expect("valid sample flow")
}

struct Example {
    flow: Flow<(), ()>,
    registry: NodeRegistry<Self>,
    route: Route,
    state: FlowState,
    condition: Entity<InputState>,
    log_line: SharedString,
    focus: FocusHandle,
    locked: bool,
    status: SharedString,
}

impl FlowHost for Example {
    type N = ();
    type E = ();

    fn flow(&self) -> (&Flow<(), ()>, &FlowState) {
        (&self.flow, &self.state)
    }

    fn flow_mut(&mut self) -> (&Flow<(), ()>, &mut FlowState) {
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

    fn request(&mut self, request: EditRequest, _: &mut Window, cx: &mut Context<Self>) {
        let (edge, status): (_, SharedString) = match &request.edit {
            Edit::Connect(_) if self.locked => {
                self.status = "Connection declined by host".into();
                cx.notify();
                return;
            }
            Edit::Connect(_) => (
                Some((EdgeId(self.flow.edges().len() as u64 + 1), ())),
                "Connected".into(),
            ),
            Edit::Move(moves) => (
                None,
                if moves.len() == 1 {
                    "Moved 1 node".into()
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
        self.status = match self.flow.apply(request, edge) {
            Ok(()) => {
                self.state.reconcile(&self.flow);
                status
            }
            Err(error) => format!("Declined: {error:?}").into(),
        };
        cx.notify();
    }
}

impl Example {
    fn branch(&self, view: NodeView<'_, ()>, _: &mut Window, _: &mut Context<Self>) -> NodeContent {
        let zoom = view.zoom;
        let inset = px(14. * zoom);
        let font = px((14. * zoom).clamp(10., 22.));
        let input = Input::new(&self.condition).aria_label("Condition");
        let input = if zoom < 0.9 {
            input.xsmall()
        } else if zoom > 1.4 {
            input.large()
        } else {
            input
        };
        let mut body = div().relative().size_full().text_size(font).child(
            div()
                .absolute()
                .top(px(10. * zoom))
                .left(inset)
                .right(inset)
                .child(input),
        );
        for (handle, label) in view.node.handles.iter().zip(["Yes", "No"]) {
            body = body.child(
                div()
                    .absolute()
                    .right(inset)
                    .top(
                        px(handle.offset * view.frame.y - gc_flow::HEADER_HEIGHT * zoom)
                            - font * 0.6,
                    )
                    .line_height(font * 1.2)
                    .child(label),
            );
        }
        NodeContent {
            title: "Branch".into(),
            body: body.into_any_element(),
        }
    }

    fn log(&self, view: NodeView<'_, ()>, _: &mut Window, cx: &mut Context<Self>) -> NodeContent {
        let zoom = view.zoom;
        let body = v_flex()
            .size_full()
            .justify_center()
            .px(px(14. * zoom))
            .gap(px(6. * zoom))
            .text_size(px((14. * zoom).clamp(10., 22.)))
            .child(div().text_color(cx.theme().muted_foreground).child(
                match self.flow.edges().len() {
                    0 => "Disconnected",
                    1 => "On yes",
                    _ => "On yes or no",
                },
            ))
            .when(!self.flow.edges().is_empty(), |body| {
                body.child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(self.log_line.clone()),
                )
            });
        NodeContent {
            title: "Log".into(),
            body: body.into_any_element(),
        }
    }
}

fn pane_size(window: &Window) -> Vec2 {
    let size = window.viewport_size();
    Vec2::new(f32::from(size.width) - 48., f32::from(size.height) - 112.)
}

impl Render for Example {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut tools = h_flex()
            .h(px(64.))
            .gap_2()
            .flex_shrink_0()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Branch & Log"),
            )
            .child(
                div()
                    .flex_1()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("  /  {:.0}%", self.state.zoom() * 100.)),
            );
        for (label, route) in [
            ("Straight", Route::Straight),
            ("Bézier", Route::Bezier),
            ("Step", Route::Step),
            ("Smooth step", Route::SmoothStep),
        ] {
            tools = tools.child(
                Button::new(label)
                    .label(label)
                    .small()
                    .selected(self.route == route)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.route = route;
                        cx.notify();
                    })),
            );
        }
        tools = tools.child(
            Button::new("fit")
                .label("Fit")
                .small()
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.state.fit_view(&this.flow, pane_size(window), 40.);
                    cx.notify();
                })),
        );
        for (id, zoom) in [("50%", 0.5), ("100%", 1.), ("200%", 2.)] {
            tools = tools.child(Button::new(id).label(id).small().on_click(cx.listener(
                move |this, _: &ClickEvent, window, cx| {
                    this.state.zoom_at(pane_size(window) * 0.5, zoom);
                    cx.notify();
                },
            )));
        }
        tools = tools
            .child(
                Button::new("lock")
                    .small()
                    .label(if self.locked {
                        "Unlock connections"
                    } else {
                        "Lock connections"
                    })
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.locked = !this.locked;
                        this.status = if this.locked {
                            "New connections locked"
                        } else {
                            "Ready"
                        }
                        .into();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("reset")
                    .small()
                    .label("Reset layout")
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.flow = document();
                        this.state = FlowState::default();
                        this.locked = false;
                        this.status = "Ready".into();
                        cx.notify();
                    })),
            );
        let pane = flow_element(self, window, cx);
        v_flex().size_full().px(px(24.)).bg(cx.theme().background).text_color(cx.theme().foreground)
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let key = event.keystroke.key.as_str();
                if key == "escape" && this.state.active() {
                    this.state.cancel();
                    this.status = "Cancelled".into();
                    cx.stop_propagation();
                    cx.notify();
                } else if matches!(key, "delete" | "backspace")
                    && this.focus.is_focused(window) && !this.state.active()
                    && let Some(request) = this.state.delete_selection(&this.flow)
                {
                    this.request(request, window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(tools)
            .child(div().flex_1().min_h_0().overflow_hidden().child(pane))
            .child(h_flex().h(px(48.)).flex_shrink_0().gap_3().text_sm().text_color(cx.theme().muted_foreground)
                .child(div().flex_1().truncate().child("Shift + click or drag to select  ·  Drag a corner to resize  ·  Delete to remove  ·  Esc to cancel"))
                .child(self.status.clone()).child(format!("{} selected  /  {} connected", self.state.selection().len(), self.flow.edges().len())))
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
                let condition =
                    cx.new(|cx| InputState::new(window, cx).default_value("branch == main"));
                cx.subscribe(&condition, |this, input, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.log_line = input.read(cx).value();
                        cx.notify();
                    }
                })
                .detach();
                cx.observe_window_activation(window, |this, window, cx| {
                    if !window.is_window_active() && this.state.active() {
                        this.state.cancel();
                        cx.notify();
                    }
                })
                .detach();
                let mut registry = NodeRegistry::default();
                registry.register("branch", Example::branch);
                registry.register("log", Example::log);
                Example {
                    registry,
                    route: Route::Bezier,
                    flow: document(),
                    state: FlowState::default(),
                    log_line: condition.read(cx).value(),
                    condition,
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
