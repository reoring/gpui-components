use std::{
    cell::{Cell, Ref, RefCell},
    ops::Range,
};

use super::*;
use gc_flow::{Rect, RunEvent, Sample};
use gpui_kit::component::{IconName, button::ButtonVariants as _, input::Input, tooltip::Tooltip};

#[derive(Default)]
pub(super) struct InspectorCache {
    group: RefCell<Option<GroupRows>>,
    latest: Cell<Option<Latest>>,
    draft_input: RefCell<Option<(Revision, u64, NodeId, SharedString)>>,
}

// Only IDs and counts are structural. Never retain drafts or run values in this list.
struct GroupRows {
    revision: Revision,
    id: NodeId,
    runnable: bool,
    inputs: Vec<EdgeId>,
    outputs: Vec<EdgeId>,
    children: Vec<NodeId>,
}

#[derive(Clone, Copy)]
struct Latest {
    run: u64,
    node: NodeId,
    seen: usize,
    index: Option<usize>,
}

impl InspectorCache {
    fn group(&self, flow: &Document, id: NodeId) -> Ref<'_, GroupRows> {
        let revision = flow.revision();
        if self
            .group
            .borrow()
            .as_ref()
            .is_none_or(|rows| rows.revision != revision || rows.id != id)
        {
            let (runnable, inputs, outputs) = match flow.subflow(id) {
                Ok(scope) => (true, scope.inputs, scope.outputs),
                Err(_) => (false, Vec::new(), Vec::new()),
            };
            let children = flow
                .nodes()
                .iter()
                .filter(|node| node.parent == Some(id))
                .map(|node| node.id)
                .collect();
            self.group.replace(Some(GroupRows {
                revision,
                id,
                runnable,
                inputs,
                outputs,
                children,
            }));
        }
        Ref::map(self.group.borrow(), |rows| rows.as_ref().unwrap())
    }

    pub(super) fn runnable(&self, flow: &Document, id: NodeId) -> bool {
        flow.node(id).is_some_and(|n| n.shape == NodeShape::Group) && self.group(flow, id).runnable
    }

    // The live log is append-only. A tick with no new events costs no search, even
    // when the selected node completed thousands of events ago.
    fn latest<'a>(&self, run: u64, node: NodeId, events: &'a [RunEvent]) -> Option<&'a RunEvent> {
        let mut last = self
            .latest
            .get()
            .filter(|last| last.run == run && last.node == node)
            .unwrap_or(Latest {
                run,
                node,
                seen: 0,
                index: None,
            });
        if last.seen < events.len() {
            if let Some(offset) = events[last.seen..].iter().rposition(|e| e.node == node) {
                last.index = Some(last.seen + offset);
            }
            last.seen = events.len();
            self.latest.set(Some(last));
        }
        last.index.map(|i| &events[i])
    }
}

pub(super) fn sample_text(sample: &Sample) -> String {
    match sample {
        Sample::Text { text, chars } => {
            let unit = if *chars == 1 { "char" } else { "chars" };
            let end = if text.chars().count() < *chars {
                "…"
            } else {
                ""
            };
            format!("{chars} {unit} · “{text}{end}”")
        }
        Sample::Number(value) => value.to_string(),
        Sample::Inactive => "Inactive".into(),
    }
}

fn clipped(id: &'static str, text: SharedString) -> impl IntoElement {
    div()
        .id(id)
        .flex_1()
        .min_w_0()
        .truncate()
        .child(text.clone())
        .tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
}

fn heading(text: impl Into<SharedString>) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

fn field(label: &'static str, value: impl Into<SharedString>, cx: &App) -> Div {
    h_flex()
        .gap_2()
        .child(
            div()
                .flex_none()
                .w(px(62.))
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .child(clipped(label, value.into()))
}

fn frame(bounds: Rect, cx: &App) -> Div {
    let at = bounds.min;
    let size = bounds.size();
    field(
        "World",
        format!(
            "({:.0}, {:.0})  ·  {:.0} × {:.0}",
            at.x, at.y, size.x, size.y
        ),
        cx,
    )
}

fn badge(status: NodeStatus, cx: &App) -> Div {
    let color = super::status_color(status, cx);
    h_flex()
        .flex_none()
        .gap_1()
        .rounded_md()
        .px(px(6.))
        .bg(color.opacity(0.12))
        .child(div().rounded_full().size(px(6.)).bg(color))
        .child(format!("{status:?}"))
}

fn jump(slot: &'static str, node: &Node<Option<Draft>>, cx: &mut Context<Example>) -> Button {
    let id = node.id;
    Button::new((slot, id.0))
        .ghost()
        .xsmall()
        .icon(IconName::ChevronRight)
        .label(format!("{} #{}", node.kind, id.0))
        .tooltip("Select and center on canvas")
        .on_click(cx.listener(move |host, _: &ClickEvent, window, cx| {
            host.reveal(id, window, cx);
        }))
}

fn port(node: &Node<Option<Draft>>, ep: Endpoint, socket: Socket) -> String {
    let kind = catalog::type_name(socket);
    let key = ep.key;
    match ep.role {
        Role::Target => format!("In {key} · {kind}"),
        Role::Source if node.kind == BRANCH.name => {
            format!("Out {key} · {} · {kind}", BRANCH.labels[key as usize])
        }
        Role::Source => format!("Out {key} · {kind}"),
    }
}

impl Example {
    pub(super) fn inspector(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let selected = self.state.selection();
        // Only the details scroll and change identity. Keep the run input mounted across
        // selection changes, including navigation from a wire or log entry.
        let (key, details) = if let Some(id) = self.state.selected_edge() {
            let edge = self.flow.edge(id).expect("reconciled edge selection");
            (("inspect-wire", id.0), self.inspect_wire(edge, cx))
        } else if selected.len() > 1 {
            (("inspect-many", 0), self.inspect_many(cx))
        } else if let Some(&id) = selected.iter().next() {
            let node = self.flow.node(id).expect("reconciled node selection");
            (("inspect-node", id.0), self.inspect_node(node, cx))
        } else {
            (
                ("inspect-empty", 0),
                v_flex()
                    .pt(px(20.))
                    .gap_1()
                    .child(heading("Nothing selected"))
                    .child(div().text_color(muted).child(
                        "Click a card title, group, relay or wire to inspect it. Shift-click titles to compare nodes.",
                    )),
            )
        };
        let panel = v_flex()
            .id(key)
            .flex_1()
            .min_h_0()
            .mt(px(8.))
            .border_t_1()
            .border_color(cx.theme().border);
        let details = details.mt(px(8.));
        let panel = if self.selected_group().is_some() {
            // Keep the group controls visible; its virtual list owns scrolling.
            panel.child(details.flex_1().min_h_0())
        } else {
            panel.overflow_y_scroll().child(details.flex_none())
        };
        v_flex()
            .id("flow-inspector")
            .flex_none()
            .w_full()
            .h(px(370.))
            .p(px(10.))
            .rounded_lg()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().muted.opacity(0.35))
            .text_xs()
            .line_height(px(18.))
            .overflow_hidden()
            .child(
                h_flex()
                    .justify_between()
                    .child(heading("Inspector"))
                    .child(div().text_color(muted).child("Run input · not saved")),
            )
            .child(
                h_flex()
                    .my(px(6.))
                    .gap_2()
                    .child(div().font_weight(FontWeight::MEDIUM).child("branch"))
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.branch_input)
                                .small()
                                .aria_label("branch")
                                .disabled(self.menu.is_some() || self.picker.is_some()),
                        ),
                    ),
            )
            .child(
                div()
                    .text_color(muted)
                    .child("branch == name  or  branch != name"),
            )
            .child(
                div()
                    .text_color(muted)
                    .child("Case-sensitive. Also accepts true or false."),
            )
            .child(panel)
            .into_any_element()
    }

    fn inspector_frame(&self, node: &Node<Option<Draft>>) -> Rect {
        let at = self.state.position(&self.flow, node);
        Rect::new(at, at + self.state.size(&self.flow, node))
    }

    fn inspect_many(&self, cx: &App) -> Div {
        let selection = self.state.selection();
        let (mut cards, mut groups, mut relays) = (0, 0, 0);
        let bounds = selection
            .iter()
            .map(|&id| {
                let node = self.flow.node(id).expect("reconciled node selection");
                match node.shape {
                    NodeShape::Card => cards += 1,
                    NodeShape::Group => groups += 1,
                    NodeShape::Reroute => relays += 1,
                }
                self.inspector_frame(node)
            })
            .reduce(Rect::union)
            .expect("multiple nodes selected");
        v_flex()
            .gap_1()
            .child(heading(format!("{} nodes selected", selection.len())))
            .child(frame(bounds, cx))
            .child(field("Cards", cards.to_string(), cx))
            .child(field("Groups", groups.to_string(), cx))
            .child(field("Relays", relays.to_string(), cx))
    }

    fn inspect_group(&self, node: &Node<Option<Draft>>, cx: &mut Context<Self>) -> Div {
        let id = node.id;
        let revision = self.flow.revision();
        let rows = self.inspector_cache.group(&self.flow, id);
        let count = rows.outputs.len() + rows.inputs.len() + rows.children.len();
        let mut title = h_flex()
            .gap_1()
            .justify_between()
            .child(heading(format!("{} #{}", node.kind, id.0)));
        if let Some(parent) = node.parent {
            let parent = self.flow.node(parent).expect("validated parent");
            title = title
                .child("Parent")
                .child(jump("inspect-parent", parent, cx));
        }
        let mut panel = v_flex()
            .gap_1()
            .child(title)
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        self.debug_button("Run group", Action::RunGroup(id), cx)
                            .primary()
                            .tooltip("Run descendants and their upstream producers"),
                    )
                    .child(
                        self.debug_button("Save subflow", Action::SaveGroup(id), cx)
                            .tooltip("Save a reusable copy without external wires"),
                    ),
            )
            .child(frame(self.inspector_frame(node), cx))
            .child(
                h_flex().child(clipped(
                    "group-counts",
                    format!(
                        "Inputs {}  ·  Outputs {}  ·  Children {}",
                        rows.inputs.len(),
                        rows.outputs.len(),
                        rows.children.len()
                    )
                    .into(),
                )),
            );
        if !rows.runnable {
            panel = panel.child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child("No executable nodes"),
            );
        }
        if count != 0 {
            let list = uniform_list(
                ("inspect-group-rows", id.0),
                count,
                cx.processor(move |this, range: Range<usize>, _, cx| {
                    if this.flow.revision() != revision {
                        return Vec::new();
                    }
                    let rows = this.inspector_cache.group(&this.flow, id);
                    range.map(|i| this.group_row(&rows, i, cx)).collect()
                }),
            )
            .size_full();
            panel = panel.child(div().flex_1().min_h_0().overflow_hidden().child(list));
        }
        panel
    }

    fn group_row(&self, rows: &GroupRows, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let row = v_flex()
            .w_full()
            .h(px(48.))
            .justify_center()
            .border_t_1()
            .border_color(cx.theme().border);
        // Exports come first: the consumer can be outside the current run. Measure
        // the internal port, not the other endpoint or a hypothetical draft value.
        let (wire, output) = if let Some(&wire) = rows.outputs.get(index) {
            (wire, true)
        } else if let Some(&wire) = rows.inputs.get(index - rows.outputs.len()) {
            (wire, false)
        } else {
            let id = rows.children[index - rows.outputs.len() - rows.inputs.len()];
            let node = self.flow.node(id).expect("cached child");
            return row
                .id(("inspect-member", id.0))
                .child(
                    h_flex()
                        .justify_between()
                        .child(jump("inspect-child", node, cx))
                        .when(node.shape != NodeShape::Group, |row| {
                            row.child(badge(self.node_status(id), cx))
                        }),
                )
                .child(frame(self.inspector_frame(node), cx))
                .into_any_element();
        };
        let Connection { source, target } = self.flow.edge(wire).expect("cached wire").connection;
        let from = self.flow.node(source.node).expect("validated source");
        let to = self.flow.node(target.node).expect("validated target");
        let ep = if output { source } else { target };
        let socket = self.flow.handle(ep).expect("validated handle").socket;
        row.id(("inspect-boundary", wire.0))
            .child(
                h_flex()
                    .gap_1()
                    .child(jump("inspect-from", from, cx))
                    .when(!output && from.kind == BRANCH.name, |row| {
                        row.child(BRANCH.labels[source.key as usize])
                    })
                    .child("→")
                    .child(jump("inspect-to", to, cx)),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_none()
                            .text_color(cx.theme().muted_foreground)
                            .child(port(if output { from } else { to }, ep, socket)),
                    )
                    .child(clipped("boundary-value", self.observed(ep))),
            )
            .into_any_element()
    }

    fn observed(&self, ep: Endpoint) -> SharedString {
        let Some(run) = self.trace() else {
            return "Not run".into();
        };
        if let Some(preview) = run.preview(ep.node) {
            let samples = match ep.role {
                Role::Target => &preview.inputs,
                Role::Source => &preview.outputs,
            };
            if let Some((_, sample)) = samples.iter().find(|(key, _)| *key == ep.key) {
                return sample_text(sample).into();
            }
        }
        if ep.role == Role::Target && self.flow.degree(ep) == 0 {
            return "Disconnected".into();
        }
        match run.status(ep.node) {
            NodeStatus::Idle => "Not run",
            NodeStatus::Queued
            | NodeStatus::Paused
            | NodeStatus::Retrying
            | NodeStatus::Running => "Waiting",
            NodeStatus::Succeeded => "Not captured",
            NodeStatus::Skipped => "Skipped",
            NodeStatus::Failed => "Failed",
            NodeStatus::Cancelled => "Cancelled",
        }
        .into()
    }

    fn inspect_node(&self, node: &Node<Option<Draft>>, cx: &mut Context<Self>) -> Div {
        if node.shape == NodeShape::Group {
            return self.inspect_group(node, cx);
        }
        let id = node.id;
        let status = self.node_status(id);
        let marked = self.has_breakpoint(id);
        let mut details = v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_1()
                    .justify_between()
                    .child(heading(format!("{} #{}", node.kind, id.0)))
                    .when(node.collapsed, |row| row.child("Collapsed"))
                    .child(badge(status, cx)),
            )
            .child(
                Button::new(("inspect-breakpoint", id.0))
                    .xsmall()
                    .selected(marked)
                    .label(menu::breakpoint_label(marked))
                    .disabled(self.menu.is_some() || self.picker.is_some())
                    .on_click(cx.listener(move |host, _: &ClickEvent, window, cx| {
                        host.run(Action::Breakpoint(id), window, cx);
                    })),
            );
        for handle in &node.handles {
            let ep = Endpoint {
                node: id,
                role: handle.role,
                key: handle.key,
            };
            let mut row = h_flex()
                .gap_2()
                .child(
                    div()
                        .size(px(7.))
                        .rounded_full()
                        .bg(self.socket_color(handle.socket, cx)),
                )
                .child(div().flex_1().child(port(node, ep, handle.socket)));
            if let Some(edge) = self.flow.incoming_single(ep) {
                let source = self
                    .flow
                    .node(edge.connection.source.node)
                    .expect("validated source");
                row = row.child(jump("inspect-upstream", source, cx));
            } else {
                let count: SharedString = match self.flow.degree(ep) {
                    0 => "Open".into(),
                    1 => "1 wire".into(),
                    n => format!("{n} wires").into(),
                };
                row = row.child(div().text_color(cx.theme().muted_foreground).child(count));
            }
            let (slot, label) = match ep.role {
                Role::Target => ("inspect-input", "Received"),
                Role::Source => ("inspect-output", "Produced"),
            };
            details = details.child(v_flex().id((slot, ep.key as usize)).child(row).child(field(
                label,
                self.observed(ep),
                cx,
            )));
        }
        if let Some(draft) = &node.data {
            if let Some(text) = draft.text(cx) {
                details = details.child(field("Draft", text.clone(), cx));
                if node.kind == BRANCH.name && self.trace().is_none() {
                    let decision = match condition::decide(&text, &self.branch) {
                        Ok(true) => field("Yes · 0 →", self.branch.clone(), cx),
                        Ok(false) => field("No · 1 →", self.branch.clone(), cx),
                        Err(reason) => field("Decision", reason, cx),
                    };
                    details = details.child(decision);
                }
            } else if let Some(value) = draft.number(cx) {
                details = details.child(field("Draft", value.to_string(), cx));
            }
        } else if self.trace().is_none() {
            let value = if node.kind == catalog::SIGNAL.name {
                "Signal not sent".into()
            } else {
                self.input_preview(id, cx)
            };
            details = details.child(field("Preview", value, cx));
        }
        if status != NodeStatus::Idle
            && let Some(run) = self.trace()
            && let Some(event) =
                self.inspector_cache
                    .latest(self.timeline.latest_number(), id, run.events())
        {
            details = details.child(field(
                "Latest",
                format!("{} · {}", event.step, event.detail),
                cx,
            ));
        }
        if let Some(parent) = node.parent {
            let parent = self.flow.node(parent).expect("validated parent");
            details = details.child(h_flex().justify_between().child("Parent").child(jump(
                "inspect-parent",
                parent,
                cx,
            )));
        }
        details.child(frame(self.inspector_frame(node), cx))
    }

    // Resolve through relays exactly as the card readouts do. In particular an inactive
    // Branch port must never display the active port's value on its wire.
    fn input_preview(&self, target: NodeId, cx: &App) -> SharedString {
        let revision = self.flow.revision();
        let mut cached = self.inspector_cache.draft_input.borrow_mut();
        if let Some((base, draft, id, text)) = cached.as_ref()
            && (*base, *draft, *id) == (revision, self.draft_revision, target)
        {
            return text.clone();
        }
        let value = match self.source(target) {
            Some(from) => match self.flow.handle(from).expect("validated source").socket {
                NUMBER => self.number_at(from, cx).map(|n| n.to_string().into()),
                _ => self.text_at(from, cx),
            },
            None => Err("Disconnected"),
        }
        .unwrap_or_else(Into::into);
        *cached = Some((revision, self.draft_revision, target, value.clone()));
        value
    }

    fn inspect_wire(&self, edge: &Edge<()>, cx: &mut Context<Self>) -> Div {
        let Connection { source, target } = edge.connection;
        let transferring = self.trace().is_some_and(|run| run.transferring(edge.id));
        let mut details = v_flex()
            .gap_1()
            .child(
                h_flex()
                    .justify_between()
                    .child(heading(format!("Wire #{}", edge.id.0)))
                    .when(transferring, |row| row.child("Transferring")),
            )
            .when(self.trace().is_none(), |details| {
                details.child(field("Preview", self.input_preview(target.node, cx), cx))
            });
        for (label, slot, ep) in [
            ("From", "inspect-from", source),
            ("To", "inspect-to", target),
        ] {
            let node = self.flow.node(ep.node).expect("validated endpoint");
            let handle = self.flow.handle(ep).expect("validated handle");
            let at = self
                .state
                .world_anchor(&self.flow, ep)
                .expect("validated anchor");
            details = details
                .child(
                    h_flex()
                        .gap_1()
                        .child(label)
                        .child(jump(slot, node, cx))
                        .child(div().flex_1())
                        .child(badge(self.node_status(ep.node), cx)),
                )
                .child(
                    div()
                        .truncate()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!(
                            "{}  ·  ({:.0}, {:.0})",
                            port(node, ep, handle.socket),
                            at.x,
                            at.y
                        )),
                )
                .child(field(
                    if ep.role == Role::Source {
                        "Produced"
                    } else {
                        "Received"
                    },
                    self.observed(ep),
                    cx,
                ));
        }
        details
    }
}
