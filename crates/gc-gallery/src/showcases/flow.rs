//! A small host for the standalone `gpui-flow` crate. Edit either message and drag
//! its output onto Preview. Double-click a wire to add a movable relay.

use gc_showcase::gpui_kit::component::{
    ActiveTheme as _,
    input::{Input, InputEvent, InputState},
    v_flex,
};
use gc_showcase::gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Hsla, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gpui_flow::{
    Connection, Edge, EdgeId, EdgeRouter, Edit, EditRequest, Endpoint, Flow, FlowHost, FlowState,
    Handle, History, MenuTarget, Node, NodeContent, NodeId, NodeRegistry, NodeShape, NodeView,
    Press, Role, Route, Socket, Vec2, flow_element,
};

const TEXT: Socket = Socket(1);

struct Messages {
    graph: Flow<Option<usize>, ()>,
    state: FlowState,
    registry: NodeRegistry<Self>,
    focus: FocusHandle,
    sources: [(Entity<InputState>, SharedString); 2],
    next: u64,
}

fn card(id: u64, kind: &str, source: Option<usize>, x: f32, y: f32) -> Node<Option<usize>> {
    let role = if source.is_some() {
        Role::Source
    } else {
        Role::Target
    };
    Node {
        id: NodeId(id),
        kind: kind.into(),
        shape: NodeShape::Card,
        collapsed: false,
        parent: None,
        position: Vec2::new(x, y),
        size: Vec2::new(258., 134.),
        min_size: Vec2::new(205., 120.),
        handles: vec![Handle {
            role,
            key: 0,
            single: role == Role::Target,
            socket: TEXT,
            offset: 0.64,
        }],
        data: source,
    }
}

impl Messages {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let cards = vec![
            card(1, "Greeting", Some(0), 48., 52.),
            card(2, "Alternative", Some(1), 48., 258.),
            card(3, "Preview", None, 514., 143.),
        ];
        let edge = Edge {
            id: EdgeId(1),
            data: (),
            connection: Connection {
                source: Endpoint {
                    node: NodeId(1),
                    role: Role::Source,
                    key: 0,
                },
                target: Endpoint {
                    node: NodeId(3),
                    role: Role::Target,
                    key: 0,
                },
            },
        };
        let mut registry = NodeRegistry::default();
        for node in &cards {
            registry.register(&node.kind, Self::body);
        }
        let sources = std::array::from_fn(|i| {
            let text = ["Hello, GPUI Flow!", "A different route"][i];
            let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
            cx.subscribe(&input, move |this, input, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.sources[i].1 = input.read(cx).value();
                    cx.notify();
                }
            })
            .detach();
            (input, text.into())
        });
        Self {
            graph: Flow::try_new(cards, vec![edge]).expect("valid message flow"),
            state: FlowState::default(),
            registry,
            focus: cx.focus_handle(),
            sources,
            next: 4,
        }
    }

    fn preview(&self, mut id: NodeId) -> SharedString {
        // A relay can be disconnected or part of a cycle while wiring.
        for _ in self.graph.nodes() {
            let target = Endpoint {
                node: id,
                role: Role::Target,
                key: 0,
            };
            let Some(wire) = self.graph.incoming_single(target) else {
                return "Not connected".into();
            };
            id = wire.connection.source.node;
            if let Some(index) = self.graph.node(id).unwrap().data {
                return self.sources[index].1.clone();
            }
        }
        "Cycle".into()
    }

    fn body(
        &self,
        view: NodeView<'_, Option<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> NodeContent {
        let node = view.node;
        let row = v_flex().size_full().justify_center().px_3();
        let body = match node.data {
            Some(i) => row.child(Input::new(&self.sources[i].0).aria_label(node.kind.clone())),
            None => row.child(div().truncate().child(self.preview(node.id))),
        };
        NodeContent {
            title: node.kind.clone().into(),
            body: body.into_any_element(),
        }
    }
}

impl FlowHost for Messages {
    type N = Option<usize>;
    type E = ();

    fn flow(&self) -> (&Flow<Self::N, ()>, &FlowState) {
        (&self.graph, &self.state)
    }
    fn flow_mut(&mut self) -> (&Flow<Self::N, ()>, &mut FlowState) {
        (&self.graph, &mut self.state)
    }
    fn registry(&self) -> &NodeRegistry<Self> {
        &self.registry
    }
    fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }
    fn router(&self, _: Option<&Edge<()>>) -> &dyn EdgeRouter {
        &Route::Bezier
    }
    fn socket_color(&self, _: Socket, cx: &App) -> Hsla {
        cx.theme().chart_2
    }

    fn request(&mut self, request: EditRequest, _: &mut Window, cx: &mut Context<Self>) {
        let new = matches!(request.edit, Edit::Connect(_)).then_some((EdgeId(self.next), ()));
        if self.graph.apply(request, new).is_ok() {
            self.next += u64::from(new.is_some());
            self.state.reconcile(&self.graph);
            cx.notify();
        }
    }

    fn reroute(&mut self, edge: EdgeId, at: Vec2, _: &mut Window, cx: &mut Context<Self>) {
        let id = NodeId(self.next);
        if let Ok(change) = self
            .graph
            .plan_reroute(edge, at, id, None, EdgeId(self.next + 1), ())
            && History::new(0).change(&mut self.graph, change).is_ok()
        {
            self.next += 2;
            self.state.select_nodes(&self.graph, [id]);
            cx.notify();
        }
    }

    fn context_menu(
        &mut self,
        target: MenuTarget,
        at: Vec2,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match target {
            MenuTarget::Node(id) => self.state.select_nodes(&self.graph, [id]),
            MenuTarget::Edge(id) => {
                self.state
                    .press(&self.graph, Press::Edge(id), self.state.screen(at))
            }
            MenuTarget::Pane => self.state.clear_selection(),
        }
        cx.notify();
    }
}

impl Render for Messages {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(v_flex().size_full().gap_3()
            .child(div().text_sm().text_color(cx.theme().muted_foreground)
                .child("Edit a message or drag its output onto Preview. Double-click the wire to add a relay."))
            .child(div().flex_1().min_h_0().w_full().border_1().border_color(cx.theme().border)
                .rounded(cx.theme().radius).overflow_hidden().child(flow_element(self, window, cx))))
    }
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "gpui-flow",
        title: "GPUI Flow",
        subject: Subject::Component("Flow"),
        size: (880, 540),
        source: include_str!("flow.rs"),
        build: |window, cx| cx.new(|cx| Messages::new(window, cx)).into(),
    }
}
