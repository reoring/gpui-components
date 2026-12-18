use super::*;
use gc_flow::{HEADER_HEIGHT, NodeContent, NodePlugin, NodeRenderer, NodeView, PluginValue};
use gpui_kit::component::{
    IndexPath, Size as ControlSize,
    input::Input,
    select::{Select, SelectEvent, SelectState},
    slider::{Slider, SliderEvent, SliderState},
    switch::Switch,
};
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use std::sync::Arc;

pub const TEXT: Socket = Socket(1);
pub const NUMBER: Socket = Socket(2);

/// Highest value a Number source emits; the lowest is zero.
const MAXIMUM: f32 = 100.;

/// Texts a Choice source offers. A saved choice must be one of them.
const PRESETS: [&str; 5] = [
    "Deploy to staging",
    "Run integration tests",
    "Roll back last release",
    "Page the on-call engineer",
    "Rotate API keys",
];

type Presets = Vec<&'static str>;

pub const fn type_name(socket: Socket) -> &'static str {
    match socket {
        TEXT => "Text",
        NUMBER => "Number",
        _ => "Any",
    }
}

/// The portable value of one card's editor. A bare string is a version 1 text, so older
/// files keep reading; cards without an editor store `null`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(untagged, deny_unknown_fields)]
pub enum DraftValue {
    Text(String),
    Number {
        number: f32,
        enabled: bool,
    },
    Choice {
        choice: String,
    },
    Plugin {
        plugin: String,
        version: u32,
        config: serde_json::Value,
    },
}

impl DraftValue {
    fn plugin(plugin: &NodePlugin, config: serde_json::Value) -> Self {
        Self::Plugin {
            plugin: plugin.kind.into(),
            version: plugin.version,
            config,
        }
    }
}

/// Cloned by history on deletion. Editors survive undo without sharing state across nodes.
#[derive(Clone)]
pub struct Draft(Editor);

#[derive(Clone)]
enum Editor {
    Text {
        input: Entity<InputState>,
        value: Entity<SharedString>,
    },
    Number {
        slider: Entity<SliderState>,
        enabled: Entity<bool>,
    },
    Choice {
        select: Entity<SelectState<Presets>>,
        chosen: Entity<&'static str>,
    },
    Plugin {
        plugin: &'static NodePlugin,
        config: Entity<serde_json::Value>,
    },
}

impl Draft {
    /// Builds fresh editor entities for one node. Callers validate `value` with
    /// [`Spec::accepts`] first. Every value change bumps `draft_revision`, which cancels a
    /// pending load, and repaints the host so downstream readouts follow at once.
    pub fn new(value: DraftValue, window: &mut Window, cx: &mut Context<Example>) -> Self {
        Self(match value {
            DraftValue::Text(text) => {
                let initial = SharedString::from(text);
                let input = cx.new(|cx| InputState::new(window, cx).default_value(initial.clone()));
                let value = cx.new(|_| initial);
                let line = value.clone();
                cx.subscribe(&input, move |host, input, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        host.draft_revision += 1;
                        let text = input.read(cx).value();
                        line.update(cx, |value, _| *value = text);
                        cx.notify();
                    }
                })
                .detach();
                Editor::Text { input, value }
            }
            DraftValue::Number { number, enabled } => {
                let slider = cx.new(|_| {
                    SliderState::new()
                        .min(0.)
                        .max(MAXIMUM)
                        .step(1.)
                        .default_value(number)
                });
                cx.subscribe(&slider, |host, _, event: &SliderEvent, cx| {
                    if matches!(event, SliderEvent::Change(_)) {
                        host.draft_revision += 1;
                        cx.notify();
                    }
                })
                .detach();
                Editor::Number {
                    slider,
                    enabled: cx.new(|_| enabled),
                }
            }
            DraftValue::Choice { choice } => {
                let ix = PRESETS
                    .iter()
                    .position(|&preset| preset == choice)
                    .expect("Spec::accepts admits presets only");
                let chosen = cx.new(|_| PRESETS[ix]);
                let select = cx.new(|cx| {
                    SelectState::new(PRESETS.to_vec(), Some(IndexPath::new(ix)), window, cx)
                });
                let line = chosen.clone();
                cx.subscribe(&select, move |host, _, event: &SelectEvent<Presets>, cx| {
                    if let SelectEvent::Confirm(Some(preset)) = event {
                        if *line.read(cx) != *preset {
                            let preset = *preset;
                            line.update(cx, |chosen, _| *chosen = preset);
                            host.draft_revision += 1;
                            cx.notify();
                        }
                    }
                })
                .detach();
                Editor::Choice { select, chosen }
            }
            DraftValue::Plugin { plugin, config, .. } => {
                let (plugin, _) = plugins::registry()
                    .get(&plugin)
                    .expect("Spec::accepts admits registered plug-ins only");
                Editor::Plugin {
                    plugin,
                    config: cx.new(|_| config),
                }
            }
        })
    }

    pub fn save(&self, cx: &App) -> DraftValue {
        match &self.0 {
            Editor::Text { value, .. } => DraftValue::Text(value.read(cx).to_string()),
            Editor::Number { slider, enabled } => DraftValue::Number {
                number: slider.read(cx).value().end(),
                enabled: *enabled.read(cx),
            },
            Editor::Choice { chosen, .. } => DraftValue::Choice {
                choice: (*chosen.read(cx)).to_owned(),
            },
            Editor::Plugin { plugin, config } => {
                DraftValue::plugin(plugin, config.read(cx).clone())
            }
        }
    }

    fn plugin_state<'a>(
        &'a self,
        cx: &'a App,
    ) -> Option<(&'static NodePlugin, &'a serde_json::Value)> {
        let Editor::Plugin { plugin, config } = &self.0 else {
            return None;
        };
        Some((*plugin, config.read(cx)))
    }

    pub(super) fn plugin_config(&self, cx: &App) -> Option<serde_json::Value> {
        self.plugin_state(cx).map(|(_, config)| config.clone())
    }

    /// The widget listener owns the host borrow: bump its revision and notify only on true.
    pub(super) fn set_plugin_config(
        &self,
        config: serde_json::Value,
        cx: &mut Context<Example>,
    ) -> bool {
        let Editor::Plugin {
            plugin,
            config: current,
        } = &self.0
        else {
            return false;
        };
        if current.read(cx) == &config || (plugin.validate)(&config).is_err() {
            return false;
        }
        current.update(cx, |value, _| *value = config);
        true
    }

    /// The editable condition or selected preset, not the result of a Branch.
    pub(super) fn text(&self, cx: &App) -> Option<SharedString> {
        match &self.0 {
            Editor::Text { value, .. } => Some(value.read(cx).clone()),
            Editor::Choice { chosen, .. } => Some((*chosen.read(cx)).into()),
            Editor::Number { .. } | Editor::Plugin { .. } => None,
        }
    }

    /// The number this editor sends out of a Number socket: zero while switched off.
    pub(super) fn number(&self, cx: &App) -> Option<f32> {
        match &self.0 {
            Editor::Number { slider, enabled } => Some(if *enabled.read(cx) {
                slider.read(cx).value().end()
            } else {
                0.
            }),
            Editor::Text { .. } | Editor::Choice { .. } | Editor::Plugin { .. } => None,
        }
    }

    fn switched_off(&self, cx: &App) -> bool {
        matches!(&self.0, Editor::Number { enabled, .. } if !*enabled.read(cx))
    }
}

/// What a card stores, and the value a new card starts with.
#[derive(Clone, Copy)]
pub(super) enum Payload {
    Plugin(&'static str),
    Empty,
    Text(&'static str),
    Number(f32),
    Choice,
}

impl Payload {
    fn initial(self) -> Option<DraftValue> {
        match self {
            Payload::Empty => None,
            Payload::Text(text) => Some(DraftValue::Text(text.into())),
            Payload::Number(number) => Some(DraftValue::Number {
                number,
                enabled: true,
            }),
            Payload::Choice => Some(DraftValue::Choice {
                choice: PRESETS[0].into(),
            }),
            Payload::Plugin(kind) => {
                let (plugin, _) = plugins::registry()
                    .get(kind)
                    .expect("plug-in specs come from the registry");
                Some(DraftValue::plugin(plugin, (plugin.defaults)()))
            }
        }
    }
}

/// Local demonstration operations, independent of user-facing names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Branch,
    Plugin(&'static str),
    Signal,
    Text,
    Number,
    Log,
    Meter,
    Length,
    Relay,
}

pub struct Spec {
    pub operation: Operation,
    pub name: &'static str,
    pub ports: &'static [Handle],
    pub labels: &'static [&'static str],
    pub render: NodeRenderer<Example>,
    pub size: Vec2,
    pub(super) min: Vec2,
    pub(super) payload: Payload,
}

pub(super) const fn input(socket: Socket) -> Handle {
    Handle {
        role: Role::Target,
        key: 0,
        offset: 0.5,
        socket,
        single: true,
    }
}
pub(super) const fn output(socket: Socket, key: u32, offset: f32) -> Handle {
    Handle {
        role: Role::Source,
        key,
        offset,
        socket,
        single: false,
    }
}

pub const BRANCH: Spec = Spec {
    operation: Operation::Branch,
    name: "Branch",
    ports: &[output(TEXT, 0, 0.62), output(TEXT, 1, 0.84)],
    labels: &["Yes", "No"],
    render: Example::branch,
    size: Vec2::new(232., 170.),
    min: Vec2::new(172., 168.),
    payload: Payload::Text("branch == main"),
};
pub const LOG: Spec = Spec {
    operation: Operation::Log,
    name: "Log",
    ports: &[input(TEXT)],
    labels: &["Text"],
    render: Example::log,
    size: Vec2::new(232., 170.),
    min: Vec2::new(140., 128.),
    payload: Payload::Empty,
};
const LENGTH: Spec = Spec {
    operation: Operation::Length,
    name: "Length",
    ports: &[input(TEXT), output(NUMBER, 0, 0.7)],
    labels: &["Text", "Number"],
    render: Example::length,
    size: Vec2::new(200., 144.),
    min: Vec2::new(160., 120.),
    payload: Payload::Empty,
};
const METER: Spec = Spec {
    operation: Operation::Meter,
    name: "Meter",
    ports: &[input(NUMBER)],
    labels: &["Number"],
    render: Example::meter,
    size: Vec2::new(180., 132.),
    min: Vec2::new(148., 120.),
    payload: Payload::Empty,
};
const NUMBER_SOURCE: Spec = Spec {
    operation: Operation::Number,
    name: "Number",
    ports: &[output(NUMBER, 0, 0.62)],
    labels: &["Number"],
    render: Example::number_source,
    size: Vec2::new(220., 150.),
    min: Vec2::new(168., 132.),
    payload: Payload::Number(40.),
};
const CHOICE: Spec = Spec {
    operation: Operation::Text,
    name: "Choice",
    ports: &[output(TEXT, 0, 0.66)],
    labels: &["Text"],
    render: Example::choice_source,
    size: Vec2::new(232., 120.),
    min: Vec2::new(176., 108.),
    payload: Payload::Choice,
};
pub(super) const SIGNAL: Spec = Spec {
    operation: Operation::Signal,
    name: "Signal",
    ports: &[output(TEXT, 0, 0.62)],
    labels: &["Text"],
    render: Example::signal_source,
    size: Vec2::new(232., 144.),
    min: Vec2::new(208., 136.),
    payload: Payload::Empty,
};
/// The single catalog read by discovery, storage and the local engine.
pub(super) fn specs() -> impl Iterator<Item = &'static Spec> {
    CATALOG.iter().copied().chain(plugins::specs())
}

pub(super) fn spec(kind: &str) -> Option<&'static Spec> {
    specs().find(|spec| spec.name == kind)
}

pub const CATALOG: &[&Spec] = &[
    &BRANCH,
    &LOG,
    &LENGTH,
    &METER,
    &NUMBER_SOURCE,
    &CHOICE,
    &SIGNAL,
];

impl Spec {
    fn initial_node(&self, id: NodeId, position: Vec2) -> Node<Option<DraftValue>> {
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
            data: self.payload.initial(),
        }
    }

    pub fn create(
        &self,
        id: NodeId,
        position: Vec2,
        window: &mut Window,
        cx: &mut Context<Example>,
    ) -> Node<Option<Draft>> {
        self.initial_node(id, position)
            .map_data(|data| data.map(|value| Draft::new(value, window, cx)))
    }

    /// Whether `data` is a value this card's editor can be built from.
    pub fn accepts(&self, data: Option<&DraftValue>) -> bool {
        match (self.payload, data) {
            (Payload::Empty, None) => true,
            (Payload::Text(_), Some(DraftValue::Text(_))) => true,
            (Payload::Number(_), Some(DraftValue::Number { number, .. })) => {
                // The slider steps by one; NaN fails the range check.
                (0. ..=MAXIMUM).contains(number) && number.fract() == 0.
            }
            (Payload::Choice, Some(DraftValue::Choice { choice })) => {
                PRESETS.contains(&choice.as_str())
            }
            (
                Payload::Plugin(kind),
                Some(DraftValue::Plugin {
                    plugin,
                    version,
                    config,
                }),
            ) => {
                plugin == kind
                    && plugins::registry()
                        .get(kind)
                        .is_some_and(|(node, _)| node.validate_config(*version, config).is_ok())
            }
            _ => false,
        }
    }
}

/// Kit controls have fixed pixel sizes; pick the one nearest the zoomed card.
fn control_size(zoom: f32) -> ControlSize {
    if zoom < 0.9 {
        ControlSize::XSmall
    } else if zoom > 1.4 {
        ControlSize::Large
    } else {
        ControlSize::Medium
    }
}

pub(super) fn body_font(zoom: f32) -> Pixels {
    px((14. * zoom).clamp(10., 22.))
}

const DISCONNECTED: &str = "Disconnected";

fn branch_port(predicate: &str, branch: &str) -> Result<u32, &'static str> {
    condition::decide(predicate, branch).map(|yes| if yes { 0 } else { 1 })
}

fn branch_output(
    predicate: &str,
    branch: &SharedString,
    key: u32,
) -> Result<SharedString, &'static str> {
    if branch_port(predicate, branch)? != key {
        return Err("Inactive");
    }
    Ok(branch.clone())
}

fn signal_output(status: NodeStatus, branch: &SharedString) -> Result<SharedString, &'static str> {
    match status {
        NodeStatus::Succeeded => Ok(branch.clone()),
        NodeStatus::Queued | NodeStatus::Paused | NodeStatus::Running | NodeStatus::Retrying => {
            Err("Waiting for signal")
        }
        NodeStatus::Idle | NodeStatus::Failed | NodeStatus::Cancelled | NodeStatus::Skipped => {
            Err("Signal not sent")
        }
    }
}

fn incoming<N>(flow: &Flow<N, ()>, node: NodeId) -> Option<Endpoint> {
    let input = Endpoint {
        node,
        role: Role::Target,
        key: 0,
    };
    Some(flow.incoming_single(input)?.connection.source)
}

/// Follow the single input back to a producer, then evaluate toward the requested output.
/// Keep borrowed configurations, not editor snapshots, on the path. A simple upstream
/// path cannot visit more nodes than the document contains, including reroutes.
fn preview_chain<'a, N>(
    flow: &'a Flow<N, ()>,
    mut from: Endpoint,
    plugin: impl Fn(&'a N) -> Option<(&'static NodePlugin, &'a serde_json::Value)>,
    source: impl FnOnce(&Node<N>, u32) -> Result<PluginValue, &'static str>,
) -> Result<PluginValue, &'static str> {
    enum Step<'a> {
        Length,
        Plugin(&'static NodePlugin, &'a serde_json::Value),
    }

    let mut steps = SmallVec::<[Step<'_>; 4]>::new();
    let mut remaining = flow.nodes().len();
    let mut value = loop {
        let node = flow.node(from.node).ok_or(DISCONNECTED)?;
        remaining = remaining.checked_sub(1).ok_or("Cycle")?;
        if node.shape != NodeShape::Reroute {
            if node.kind == LENGTH.name {
                steps.push(Step::Length);
            } else if let Some((plugin, config)) = plugin(&node.data) {
                steps.push(Step::Plugin(plugin, config));
            } else {
                break source(node, from.key)?;
            }
        }
        from = incoming(flow, node.id).ok_or(DISCONNECTED)?;
    };
    while let Some(step) = steps.pop() {
        value = match step {
            Step::Length => {
                let PluginValue::Text(text) = value else {
                    return Err("Wrong input type");
                };
                PluginValue::Number(text.chars().count() as f64)
            }
            Step::Plugin(plugin, config) => plugin.run(config, value)?,
        };
    }
    Ok(value)
}

impl Example {
    fn branch(
        &self,
        view: NodeView<'_, Option<Draft>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> NodeContent {
        let zoom = view.zoom;
        let inset = px(14. * zoom);
        let font = body_font(zoom);
        let Some(Draft(Editor::Text { input, value })) = view.node.data.as_ref() else {
            unreachable!("branch owns a text editor");
        };
        let port = branch_port(value.read(cx), &self.branch);
        // At 50% the fixed-height Kit editor still needs room above the first port.
        let top = if zoom < 0.9 { 4. } else { 10. };
        let input = Input::new(input)
            .aria_label("Condition")
            .with_size(control_size(zoom));
        let mut body = div().relative().size_full().text_size(font).child(
            div()
                .absolute()
                .top(px(top * zoom))
                .left(inset)
                .right(inset)
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .child(input),
        );
        for (handle, &label) in view.node.handles.iter().zip(BRANCH.labels) {
            let active = port == Ok(handle.key);
            let hint = match (port, handle.key) {
                (Ok(_), 0) => "If true",
                (Ok(_), _) => "If false",
                (Err(_), 0) if view.frame.x < 128. => "Error",
                (Err(error), 0) => error,
                (Err(_), _) => "",
            };
            body = body.child(
                h_flex()
                    .absolute()
                    .left(inset)
                    .right(px((14. * zoom).max(12.)))
                    .top(px(handle.offset * view.frame.y - HEADER_HEIGHT * zoom) - font * 0.6)
                    .line_height(font * 1.2)
                    .justify_between()
                    .text_color(cx.theme().muted_foreground)
                    .when(active, |row| {
                        row.text_color(cx.theme().foreground)
                            .font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(
                        div()
                            .when(port.is_err(), |hint| hint.text_color(cx.theme().danger))
                            .child(hint),
                    )
                    .child(
                        h_flex()
                            .gap(px(4. * zoom))
                            .when(active, |port| port.child("→"))
                            .child(label),
                    ),
            );
        }
        NodeContent {
            title: "Branch".into(),
            body: body.into_any_element(),
        }
    }

    /// A slider from 0 to 100 behind an output switch. Switched off, the card disables the
    /// slider, mutes its reading and sends zero.
    fn number_source(
        &self,
        view: NodeView<'_, Option<Draft>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> NodeContent {
        let zoom = view.zoom;
        let Some(Draft(Editor::Number { slider, enabled })) = view.node.data.as_ref() else {
            unreachable!("a Number source owns a slider");
        };
        let on = *enabled.read(cx);
        let value = slider.read(cx).value().end();
        let muted = cx.theme().muted_foreground;
        let gate = enabled.clone();
        // Below 0.9 a minimum-width row has about 70 px: only the bare track and a short
        // reading fit beside each other.
        let roomy = zoom >= 0.9;
        let switch = Switch::new(("gc-flow-number-output", view.node.id.0))
            .with_size(control_size(zoom))
            .accessibility_label("Send number");
        let switch = if roomy {
            switch.label("Output")
        } else {
            switch
        };
        let switch = switch
            .checked(on)
            .on_click(cx.listener(move |host, on: &bool, _, cx| {
                gate.update(cx, |enabled, _| *enabled = *on);
                host.draft_revision += 1;
                cx.notify();
            }));
        let reading: SharedString = if on {
            format!("{value:.0}").into()
        } else if roomy {
            "0 · off".into()
        } else {
            "0".into()
        };
        let reading = div()
            .flex_none()
            .font_weight(FontWeight::MEDIUM)
            .text_color(if on { cx.theme().foreground } else { muted })
            .child(reading);
        let body = v_flex()
            .size_full()
            .justify_center()
            .px(px(14. * zoom))
            .gap(px(8. * zoom))
            .text_size(body_font(zoom))
            .child(
                h_flex()
                    .justify_between()
                    .gap(px(8. * zoom))
                    .child(switch)
                    .child(reading),
            )
            .child(
                Slider::new(slider)
                    .flex_none()
                    .h(px(24.))
                    .accessibility_label("Number")
                    .disabled(!on),
            );
        NodeContent {
            title: "Number".into(),
            body: body.into_any_element(),
        }
    }

    /// A select of preset texts.
    fn choice_source(
        &self,
        view: NodeView<'_, Option<Draft>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> NodeContent {
        let zoom = view.zoom;
        let Some(Draft(Editor::Choice { select, .. })) = view.node.data.as_ref() else {
            unreachable!("a Choice source owns a preset select");
        };
        let body = v_flex()
            .size_full()
            .justify_center()
            .px(px(14. * zoom))
            .text_size(body_font(zoom))
            .child(
                div().w_full().child(
                    Select::new(select)
                        .with_size(control_size(zoom))
                        .accessibility_label("Preset")
                        // The menu stays readable when the card is zoomed out.
                        .menu_width(px(240.)),
                ),
            );
        NodeContent {
            title: "Choice".into(),
            body: body.into_any_element(),
        }
    }

    fn signal_source(
        &self,
        view: NodeView<'_, Option<Draft>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> NodeContent {
        let status = self.node_status(view.node.id);
        if status == NodeStatus::Succeeded {
            return readout(view, "Branch sent", Ok(self.branch.clone()), cx);
        }
        let pending = self.signal_pending();
        let caption = match status {
            NodeStatus::Failed | NodeStatus::Cancelled | NodeStatus::Skipped => "Signal not sent",
            NodeStatus::Running
                if self
                    .trace()
                    .is_some_and(|run| run.phase() == gc_flow::RunPhase::Transferring) =>
            {
                "Sending branch…"
            }
            NodeStatus::Queued
            | NodeStatus::Paused
            | NodeStatus::Running
            | NodeStatus::Retrying
                if !pending =>
            {
                "Signal received"
            }
            _ if view.frame.x < 176. => "Release branch",
            _ => "Releases this run’s branch",
        };
        let zoom = view.zoom;
        let font = body_font(zoom);
        let body = v_flex()
            .size_full()
            .justify_center()
            .items_center()
            .gap(px(6. * zoom))
            .text_size(font)
            .line_height(font * 1.2)
            .child(div().text_color(cx.theme().muted_foreground).child(caption))
            .child(
                Button::new(("gc-flow-signal", view.node.id.0))
                    .with_size(control_size(zoom))
                    .label("Send signal")
                    .tooltip("Release the current branch for this run")
                    .disabled(!pending)
                    .on_click(cx.listener(|host, _: &ClickEvent, window, cx| {
                        host.run(Action::Signal, window, cx)
                    })),
            );
        NodeContent {
            title: SIGNAL.name.into(),
            body: body.into_any_element(),
        }
    }

    pub(super) fn source(&self, mut node: NodeId) -> Option<Endpoint> {
        // A cycle of relays has no producer. Do not recurse or allocate a visited set.
        for _ in 0..self.flow.nodes().len() {
            let from = incoming(&self.flow, node)?;
            if self.flow.node(from.node)?.shape != NodeShape::Reroute {
                return Some(from);
            }
            node = from.node;
        }
        None
    }

    fn text_source(
        &self,
        node: &Node<Option<Draft>>,
        key: u32,
        cx: &App,
    ) -> Result<SharedString, &'static str> {
        if node.kind == SIGNAL.name {
            return signal_output(self.node_status(node.id), &self.branch);
        }
        let draft = node.data.as_ref().ok_or(DISCONNECTED)?;
        if let Editor::Text { value, .. } = &draft.0 {
            return branch_output(value.read(cx), &self.branch, key);
        }
        draft.text(cx).ok_or(DISCONNECTED)
    }

    pub(super) fn preview_value(
        &self,
        from: Endpoint,
        cx: &App,
    ) -> Result<PluginValue, &'static str> {
        preview_chain(
            &self.flow,
            from,
            |data| data.as_ref()?.plugin_state(cx),
            |node, key| {
                if let Some(n) = node.data.as_ref().and_then(|draft| draft.number(cx)) {
                    return Ok(PluginValue::Number(n.into()));
                }
                let text = self.text_source(node, key, cx)?;
                Ok(PluginValue::Text(Arc::new(text.to_string())))
            },
        )
    }

    pub(super) fn text_at(&self, from: Endpoint, cx: &App) -> Result<SharedString, &'static str> {
        let node = self.flow.node(from.node).ok_or(DISCONNECTED)?;
        // Keep direct Branch, Choice and Signal readouts shared across frames.
        if node.shape != NodeShape::Reroute
            && !matches!(node.data.as_ref(), Some(Draft(Editor::Plugin { .. })))
        {
            return self.text_source(node, from.key, cx);
        }
        match self.preview_value(from, cx)? {
            PluginValue::Text(text) => Ok(Arc::unwrap_or_clone(text).into()),
            PluginValue::Number(_) => Err("Expected text"),
        }
    }

    fn length_at(&self, node: NodeId, cx: &App) -> Result<usize, &'static str> {
        let from = self.source(node).ok_or(DISCONNECTED)?;
        Ok(self.text_at(from, cx)?.chars().count())
    }

    pub(super) fn number_at(&self, from: Endpoint, cx: &App) -> Result<f64, &'static str> {
        match self.preview_value(from, cx)? {
            PluginValue::Number(number) => Ok(number),
            PluginValue::Text(_) => Err("Expected number"),
        }
    }

    fn log(
        &self,
        view: NodeView<'_, Option<Draft>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> NodeContent {
        let source = self.source(view.node.id);
        let producer = source.and_then(|ep| Some((ep.key, self.flow.node(ep.node)?)));
        let caption = match producer {
            Some((0, node)) if node.kind == BRANCH.name => "On yes",
            Some((_, node)) if node.kind == BRANCH.name => "On no",
            Some((_, node)) if node.kind == CHOICE.name => "Preset",
            Some((_, node)) if node.kind == SIGNAL.name => "Signal",
            _ => "Text",
        };
        readout(
            view,
            caption,
            source
                .ok_or(DISCONNECTED)
                .and_then(|ep| self.text_at(ep, cx)),
            cx,
        )
    }

    fn length(
        &self,
        view: NodeView<'_, Option<Draft>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> NodeContent {
        let length = self.length_at(view.node.id, cx);
        readout(
            view,
            "Text → Number",
            length.map(|count| {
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
        let source = self.source(view.node.id);
        let off = source
            .and_then(|ep| self.flow.node(ep.node)?.data.as_ref())
            .is_some_and(|draft| draft.switched_off(cx));
        readout(
            view,
            if off {
                "Number · switched off"
            } else {
                "Number"
            },
            source
                .ok_or(DISCONNECTED)
                .and_then(|ep| self.number_at(ep, cx))
                .map(|n| n.to_string().into()),
            cx,
        )
    }
}

pub(super) fn readout(
    view: NodeView<'_, Option<Draft>>,
    caption: &'static str,
    value: Result<SharedString, &'static str>,
    cx: &App,
) -> NodeContent {
    let zoom = view.zoom;
    let reading = match value {
        Ok(text) => div().child(text),
        Err(reason) => div().text_color(cx.theme().muted_foreground).child(reason),
    };
    let body = v_flex()
        .size_full()
        .justify_center()
        .px(px(14. * zoom))
        .gap(px(6. * zoom))
        .text_size(body_font(zoom))
        .child(div().text_color(cx.theme().muted_foreground).child(caption))
        .child(reading.truncate().font_weight(FontWeight::MEDIUM));
    NodeContent {
        title: view.node.kind.clone().into(),
        body: body.into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the GPUI glob exports a `test` attribute that shadows `#[test]`.
    use super::{
        CATALOG, DISCONNECTED, DraftValue, PRESETS, SharedString, Spec, TEXT, branch_output, input,
        output, plugins, preview_chain, signal_output,
    };
    use gc_flow::NodeStatus::*;
    use gc_flow::{
        Connection, Edge, EdgeId, Endpoint, Flow, Node, NodeId, NodeShape, PluginValue, Role, Vec2,
    };
    use serde_json::json;
    use std::sync::Arc;

    fn spec(name: &str) -> &'static Spec {
        CATALOG.iter().copied().find(|s| s.name == name).unwrap()
    }

    fn parse(json: &str) -> Option<DraftValue> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn plugin_drafts_require_matching_kind_version_and_valid_config() {
        let scale = super::spec("Scale").unwrap();
        let initial = scale.payload.initial().unwrap();
        let mut saved = serde_json::to_value(&initial).unwrap();
        assert_eq!(saved["config"], json!({"factor": 2.0}));
        saved["config"]["factor"] = json!(0.5);
        let restored = parse(&saved.to_string());
        assert!(scale.accepts(restored.as_ref()));
        assert_eq!(scale.payload.initial(), Some(initial));
        assert!(!scale.accepts(None));
        for (field, bad) in [
            ("plugin", json!("Format")),
            ("version", json!(saved["version"].as_u64().unwrap() + 1)),
            ("config", json!({"factor": 3.0})),
            ("config", json!(null)),
        ] {
            let mut invalid = saved.clone();
            invalid[field] = bad;
            assert!(
                !scale.accepts(parse(&invalid.to_string()).as_ref()),
                "{field}"
            );
        }
        let format = super::spec("Format").unwrap();
        let draft = format.payload.initial();
        let mut encoded = serde_json::to_value(&draft).unwrap();
        assert!(format.accepts(parse(&encoded.to_string()).as_ref()));
        assert_eq!(
            encoded.as_object_mut().unwrap().remove("config"),
            Some(json!(null))
        );
        assert!(serde_json::from_value::<DraftValue>(encoded).is_err());
        assert!(!format.accepts(None));
        assert!(!super::spec("Parse").unwrap().accepts(draft.as_ref()));
    }

    fn preview(kinds: &[&str], cycle: bool, branch: &str) -> Result<PluginValue, &'static str> {
        let nodes = kinds
            .iter()
            .enumerate()
            .map(|(i, &kind)| {
                let id = NodeId(i as u64);
                if kind == "Reroute" {
                    return Node {
                        id,
                        kind: kind.into(),
                        shape: NodeShape::Reroute,
                        collapsed: false,
                        parent: None,
                        handles: vec![input(TEXT), output(TEXT, 0, 0.5)],
                        position: Vec2::ZERO,
                        size: Vec2::new(16., 16.),
                        min_size: Vec2::new(1., 1.),
                        data: None,
                    };
                }
                super::spec(kind).unwrap().initial_node(id, Vec2::ZERO)
            })
            .collect();
        let end = kinds.len() as u64 - 1;
        let source = |id| Endpoint {
            node: NodeId(id),
            role: Role::Source,
            // Wire the No port: the default predicate selects Yes only for "main".
            key: u32::from(id == 0 && kinds[0] == "Branch"),
        };
        let edges = (u64::from(!cycle)..=end)
            .map(|id| Edge {
                id: EdgeId(id),
                connection: Connection {
                    source: source(if id == 0 { end } else { id - 1 }),
                    target: Endpoint {
                        node: NodeId(id),
                        role: Role::Target,
                        key: 0,
                    },
                },
                data: (),
            })
            .collect();
        let flow = Flow::try_new(nodes, edges).unwrap();
        preview_chain(
            &flow,
            source(end),
            |data| {
                let DraftValue::Plugin { plugin, config, .. } = data.as_ref()? else {
                    return None;
                };
                Some((plugins::registry().get(plugin).unwrap().0, config))
            },
            |node, key| {
                let DraftValue::Text(predicate) = node.data.as_ref().unwrap() else {
                    panic!("expected a Branch producer");
                };
                let text = branch_output(predicate, &branch.to_owned().into(), key)?;
                Ok(PluginValue::Text(Arc::new(text.to_string())))
            },
        )
    }

    #[test]
    fn previews_follow_typed_chains_without_narrowing_or_losing_errors() {
        let kinds = ["Branch", "Reroute", "Parse", "Scale", "Format", "Length"];
        assert_eq!(
            preview(&kinds[..3], false, "1e100"),
            Ok(PluginValue::Number(1e100))
        );
        assert_eq!(
            preview(&kinds[..4], false, " 0.625 "),
            Ok(PluginValue::Number(1.25))
        );
        assert_eq!(preview(&kinds, false, "0.625"), Ok(PluginValue::Number(4.)));
        assert_eq!(preview(&kinds, false, "main"), Err("Inactive"));
        let parse = plugins::registry().get("Parse").unwrap().0;
        let invalid = parse
            .run(
                &(parse.defaults)(),
                PluginValue::Text(Arc::new("NaN".into())),
            )
            .unwrap_err();
        assert_eq!(preview(&kinds, false, "NaN"), Err(invalid));
        assert_eq!(preview(&["Parse", "Scale"], false, ""), Err(DISCONNECTED));
    }

    #[test]
    fn conversion_cycles_stop_even_through_relays_and_length() {
        assert_eq!(preview(&["Parse", "Format"], true, ""), Err("Cycle"));
        assert_eq!(
            preview(&["Length", "Format", "Reroute"], true, ""),
            Err("Cycle")
        );
    }

    #[test]
    fn version_one_payloads_still_read() {
        let text = parse(r#""branch == main""#);
        assert_eq!(text, Some(DraftValue::Text("branch == main".into())));
        assert!(spec("Branch").accepts(text.as_ref()));
        assert!(!spec("Branch").accepts(None));
        for name in ["Log", "Length", "Meter"] {
            assert!(spec(name).accepts(parse("null").as_ref()));
            assert!(!spec(name).accepts(text.as_ref()));
        }
    }

    #[test]
    fn preview_delivers_context_only_on_the_picked_output() {
        let branch = SharedString::from("feature/a-b");
        for (predicate, active) in [("branch != main", 0), ("branch == main", 1)] {
            assert_eq!(branch_output(predicate, &branch, active).unwrap(), branch);
            assert_eq!(
                branch_output(predicate, &branch, 1 - active),
                Err("Inactive")
            );
            assert_eq!(
                branch_output("branch =", &branch, active),
                Err("Invalid condition")
            );
        }
    }

    #[test]
    fn signal_is_a_text_source_without_a_saved_value() {
        let signal = spec("Signal");
        assert!(signal.accepts(parse("null").as_ref()));
        assert!(!signal.accepts(parse(r#""main""#).as_ref()));
        let [output] = signal.ports else {
            panic!("Signal must have a single output");
        };
        assert_eq!(output.role, gc_flow::Role::Source);
        assert_eq!(output.key, 0);
        assert!(spec("Log").ports[0].socket.accepts(output.socket));
        assert!(!spec("Meter").ports[0].socket.accepts(output.socket));
    }

    #[test]
    fn signal_preview_waits_for_delivery_and_clears_on_reset() {
        let branch = SharedString::from("feature/東京");
        for status in [Queued, Paused, Retrying, Running] {
            assert_eq!(signal_output(status, &branch), Err("Waiting for signal"));
        }
        assert_eq!(signal_output(Succeeded, &branch).unwrap(), branch);
        for status in [Idle, Failed, Cancelled, Skipped] {
            assert_eq!(signal_output(status, &branch), Err("Signal not sent"));
        }
    }

    #[test]
    fn legacy_free_text_remains_an_editable_branch_draft() {
        let json = r#""Send a notification""#;
        let draft = parse(json);
        assert!(spec("Branch").accepts(draft.as_ref()));
        assert_eq!(serde_json::to_string(&draft).unwrap(), json);
    }

    #[test]
    fn numbers_round_trip_within_the_slider_range() {
        let off = DraftValue::Number {
            number: 40.,
            enabled: false,
        };
        let json = serde_json::to_string(&off).unwrap();
        assert_eq!(parse(&json), Some(off.clone()));
        let number = spec("Number");
        assert!(number.accepts(Some(&off)));
        assert!(number.accepts(parse(r#"{"number":100,"enabled":true}"#).as_ref()));
        for bad in [
            r#"{"number":101,"enabled":true}"#,
            r#"{"number":-1,"enabled":true}"#,
            r#"{"number":40.5,"enabled":true}"#,
            r#""40""#,
            "null",
        ] {
            assert!(!number.accepts(parse(bad).as_ref()), "{bad}");
        }
        assert!(serde_json::from_str::<Option<DraftValue>>(r#"{"number":4}"#).is_err());
        assert!(
            serde_json::from_str::<Option<DraftValue>>(
                r#"{"number":4,"enabled":true,"choice":"x"}"#
            )
            .is_err()
        );
    }

    #[test]
    fn choices_accept_presets_only() {
        let choice = spec("Choice");
        let preset = DraftValue::Choice {
            choice: PRESETS[1].into(),
        };
        let json = serde_json::to_string(&preset).unwrap();
        assert_eq!(parse(&json), Some(preset.clone()));
        assert!(choice.accepts(Some(&preset)));
        assert!(!choice.accepts(parse(r#"{"choice":"Format disk"}"#).as_ref()));
        assert!(!choice.accepts(Some(&DraftValue::Text(PRESETS[1].into()))));
        assert!(!spec("Number").accepts(Some(&preset)));
        assert!(!spec("Branch").accepts(Some(&preset)));
    }
}
