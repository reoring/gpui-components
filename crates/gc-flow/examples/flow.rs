//! `cargo run --locked -p gc-flow --example flow`
//! Drag No to Log. Turn on the lock to see the host decline a valid request.
#![forbid(unsafe_code)]

use gc_flow::{
    Connection, Edge, EdgeId, Edit, EditRequest, Endpoint, Flow, FlowHost, FlowState, Handle, Node,
    NodeId, Role, Vec2, flow_element,
};
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    button::Button,
    h_flex,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gpui_kit::{prelude::*, *};

const BRANCH: NodeId = NodeId(1);
const LOG: NodeId = NodeId(2);
const TITLE: &str = "Flow — Branch & Log";

#[derive(Clone, Copy)]
enum Kind {
    Branch,
    Log,
}

fn document() -> Flow<Kind, ()> {
    let size = Vec2::new(232., 170.);
    let branch = Node {
        id: BRANCH,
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
        data: Kind::Branch,
    };
    let log = Node {
        id: LOG,
        position: Vec2::new(680., 158.),
        size,
        handles: vec![Handle {
            role: Role::Target,
            key: 0,
            offset: 0.5,
        }],
        data: Kind::Log,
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
    flow: Flow<Kind, ()>,
    state: FlowState,
    condition: Entity<InputState>,
    log_line: SharedString,
    focus: FocusHandle,
    locked: bool,
    status: SharedString,
}

impl FlowHost for Example {
    type N = Kind;
    type E = ();

    fn flow(&self) -> (&Flow<Kind, ()>, &FlowState) {
        (&self.flow, &self.state)
    }

    fn flow_mut(&mut self) -> (&Flow<Kind, ()>, &mut FlowState) {
        (&self.flow, &mut self.state)
    }

    fn request(&mut self, request: EditRequest, _: &mut Window, cx: &mut Context<Self>) {
        let edge = match request.edit {
            Edit::Connect(_) if self.locked => {
                self.status = "Connection declined by host".into();
                cx.notify();
                return;
            }
            Edit::Connect(_) => Some((EdgeId(self.flow.edges().len() as u64 + 1), ())),
            Edit::Move { .. } => None,
        };
        self.status = match self.flow.apply(request, edge) {
            Ok(()) => match request.edit {
                Edit::Connect(_) => "Connected".into(),
                Edit::Move { position, .. } => {
                    format!("Moved to {:.0}, {:.0}", position.x, position.y).into()
                }
            },
            Err(error) => format!("Declined: {error:?}").into(),
        };
        cx.notify();
    }

    fn title(&self, node: &Node<Kind>) -> SharedString {
        match node.data {
            Kind::Branch => "Branch",
            Kind::Log => "Log",
        }
        .into()
    }

    fn body(
        &self,
        node: &Node<Kind>,
        zoom: f32,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let inset = px(14. * zoom);
        let font = px((14. * zoom).clamp(10., 22.));
        let body = div().relative().size_full().text_size(font);
        match node.data {
            Kind::Branch => {
                let input = Input::new(&self.condition).aria_label("Condition");
                let input = if zoom < 0.9 {
                    input.xsmall()
                } else if zoom > 1.4 {
                    input.large()
                } else {
                    input
                };
                let mut branch = body.child(
                    div()
                        .absolute()
                        .top(px(10. * zoom))
                        .left(inset)
                        .right(inset)
                        .child(input),
                );
                for (handle, label) in node.handles.iter().zip(["Yes", "No"]) {
                    branch = branch.child(
                        div()
                            .absolute()
                            .right(inset)
                            .top(
                                px((handle.offset * node.size.y - gc_flow::HEADER_HEIGHT) * zoom)
                                    - font * 0.6,
                            )
                            .line_height(font * 1.2)
                            .child(label),
                    );
                }
                branch.into_any_element()
            }
            Kind::Log => body
                .child(
                    v_flex()
                        .size_full()
                        .justify_center()
                        .px(inset)
                        .gap(px(6. * zoom))
                        .child(div().text_color(cx.theme().muted_foreground).child(
                            if self.flow.edges().len() == 1 {
                                "On yes"
                            } else {
                                "On yes or no"
                            },
                        ))
                        .child(
                            div()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(self.log_line.clone()),
                        ),
                )
                .into_any_element(),
        }
    }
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
        for (id, zoom) in [("50%", 0.5), ("100%", 1.), ("200%", 2.)] {
            tools = tools.child(Button::new(id).label(id).small().on_click(cx.listener(
                move |this, _: &ClickEvent, window, cx| {
                    let size = window.viewport_size();
                    let center = Vec2::new(
                        f32::from(size.width) * 0.5 - 24.,
                        f32::from(size.height) * 0.5 - 56.,
                    );
                    this.state.zoom_at(center, zoom);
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
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" && this.state.active() {
                    this.state.cancel();
                    this.status = "Cancelled".into();
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(tools)
            .child(div().flex_1().min_h_0().overflow_hidden().child(pane))
            .child(h_flex().h(px(48.)).flex_shrink_0().gap_3().text_sm().text_color(cx.theme().muted_foreground)
                .child(div().flex_1().child("Drag a header to move  ·  Drag the grid to pan  ·  Connect No to Log  ·  Esc to cancel"))
                .child(self.status.clone()).child(format!("{} / 2 connected", self.flow.edges().len())))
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
                Example {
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
