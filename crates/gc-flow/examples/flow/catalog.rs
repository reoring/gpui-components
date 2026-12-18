use super::*;
use gc_flow::{HEADER_HEIGHT, NodeContent, NodeRenderer, NodeView};
use gpui_kit::component::input::Input;

pub const TEXT: Socket = Socket(1);
pub const NUMBER: Socket = Socket(2);

pub fn type_name(socket: Socket) -> &'static str {
    match socket {
        TEXT => "Text",
        NUMBER => "Number",
        _ => "Any",
    }
}

/// Cloned by history on deletion. Editors survive undo without sharing state across nodes.
#[derive(Clone)]
pub struct Draft {
    input: Entity<InputState>,
    value: Entity<SharedString>,
}

impl Draft {
    pub(super) fn new(
        initial: SharedString,
        window: &mut Window,
        cx: &mut Context<Example>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(initial.clone()));
        let value = cx.new(|_| initial);
        let line = value.clone();
        cx.subscribe(&input, move |host, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                host.text_revision += 1;
                let text = input.read(cx).value();
                line.update(cx, |value, _| *value = text);
                cx.notify();
            }
        })
        .detach();
        Self { input, value }
    }

    pub(super) fn text(&self, cx: &App) -> String {
        self.value.read(cx).to_string()
    }
}

pub struct Spec {
    pub name: &'static str,
    pub ports: &'static [Handle],
    pub labels: &'static [&'static str],
    pub render: NodeRenderer<Example>,
    pub size: Vec2,
    pub(super) min: Vec2,
    pub(super) editor: bool,
}

const fn input(socket: Socket) -> Handle {
    Handle {
        role: Role::Target,
        key: 0,
        offset: 0.5,
        socket,
        single: true,
    }
}
const fn output(socket: Socket, key: u32, offset: f32) -> Handle {
    Handle {
        role: Role::Source,
        key,
        offset,
        socket,
        single: false,
    }
}

pub const BRANCH: Spec = Spec {
    name: "Branch",
    ports: &[output(TEXT, 0, 0.62), output(TEXT, 1, 0.84)],
    labels: &["Yes", "No"],
    render: Example::branch,
    size: Vec2::new(232., 170.),
    min: Vec2::new(172., 168.),
    editor: true,
};
pub const LOG: Spec = Spec {
    name: "Log",
    ports: &[input(TEXT)],
    labels: &["Text"],
    render: Example::log,
    size: Vec2::new(232., 170.),
    min: Vec2::new(140., 128.),
    editor: false,
};
pub const CATALOG: &[&Spec] = &[
    &BRANCH,
    &LOG,
    &Spec {
        name: "Length",
        ports: &[input(TEXT), output(NUMBER, 0, 0.7)],
        labels: &["Text", "Number"],
        render: Example::length,
        size: Vec2::new(200., 144.),
        min: Vec2::new(160., 120.),
        editor: false,
    },
    &Spec {
        name: "Meter",
        ports: &[input(NUMBER)],
        labels: &["Number"],
        render: Example::meter,
        size: Vec2::new(180., 132.),
        min: Vec2::new(148., 120.),
        editor: false,
    },
];

impl Spec {
    pub fn create(
        &self,
        id: NodeId,
        position: Vec2,
        window: &mut Window,
        cx: &mut Context<Example>,
    ) -> Node<Option<Draft>> {
        Node {
            shape: gc_flow::NodeShape::Card,
            collapsed: false,
            id,
            kind: self.name.into(),
            parent: None,
            position,
            size: self.size,
            min_size: self.min,
            handles: self.ports.to_vec(),
            data: self
                .editor
                .then(|| Draft::new("branch == main".into(), window, cx)),
        }
    }
}

impl Example {
    fn branch(
        &self,
        view: NodeView<'_, Option<Draft>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> NodeContent {
        let zoom = view.zoom;
        let inset = px(14. * zoom);
        let font = px((14. * zoom).clamp(10., 22.));
        let draft = view.node.data.as_ref().expect("branch owns a text editor");
        let input = Input::new(&draft.input).aria_label("Condition");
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
        for (handle, &label) in view.node.handles.iter().zip(BRANCH.labels) {
            body = body.child(
                div()
                    .absolute()
                    .right(inset)
                    .top(px(handle.offset * view.frame.y - HEADER_HEIGHT * zoom) - font * 0.6)
                    .line_height(font * 1.2)
                    .child(label),
            );
        }
        NodeContent {
            title: "Branch".into(),
            body: body.into_any_element(),
        }
    }

    fn source(&self, mut node: NodeId) -> Option<Endpoint> {
        // A cycle of relays has no producer. Do not recurse or allocate a visited set.
        for _ in 0..self.flow.nodes().len() {
            let from = self
                .flow
                .incoming_single(Endpoint {
                    node,
                    role: Role::Target,
                    key: 0,
                })?
                .connection
                .source;
            if self.flow.node(from.node)?.shape != NodeShape::Reroute {
                return Some(from);
            }
            node = from.node;
        }
        None
    }

    fn text(&self, from: Endpoint, cx: &App) -> Option<SharedString> {
        let node = self.flow.node(from.node)?;
        Some(node.data.as_ref()?.value.read(cx).clone())
    }

    fn log(
        &self,
        view: NodeView<'_, Option<Draft>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> NodeContent {
        let source = self.source(view.node.id);
        let caption = match source {
            Some(ep) if ep.key == 0 => "On yes",
            Some(_) => "On no",
            None => "Text",
        };
        readout(view, caption, source.and_then(|ep| self.text(ep, cx)), cx)
    }

    fn length(
        &self,
        view: NodeView<'_, Option<Draft>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> NodeContent {
        let text = self.source(view.node.id).and_then(|ep| self.text(ep, cx));
        readout(
            view,
            "Text → Number",
            text.map(|s| {
                let count = s.chars().count();
                format!("{count} character{}", if count == 1 { "" } else { "s" }).into()
            }),
            cx,
        )
    }

    fn meter(
        &self,
        view: NodeView<'_, Option<Draft>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> NodeContent {
        let text = self
            .source(view.node.id)
            .and_then(|ep| self.source(ep.node))
            .and_then(|ep| self.text(ep, cx));
        readout(
            view,
            "Number",
            text.map(|s| s.chars().count().to_string().into()),
            cx,
        )
    }
}

fn readout(
    view: NodeView<'_, Option<Draft>>,
    caption: &'static str,
    value: Option<SharedString>,
    cx: &App,
) -> NodeContent {
    let zoom = view.zoom;
    let body = v_flex()
        .size_full()
        .justify_center()
        .px(px(14. * zoom))
        .gap(px(6. * zoom))
        .text_size(px((14. * zoom).clamp(10., 22.)))
        .child(div().text_color(cx.theme().muted_foreground).child(caption))
        .child(
            div()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child(value.unwrap_or_else(|| "Disconnected".into())),
        );
    NodeContent {
        title: view.node.kind.clone().into(),
        body: body.into_any_element(),
    }
}
