use super::*;
use gc_flow::Rect;
use gpui_kit::component::{IconName, button::ButtonVariants as _, input::Input};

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
        .child(div().flex_1().min_w_0().truncate().child(value.into()))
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
    let name = match ep.role {
        Role::Target => "In",
        Role::Source if node.kind == BRANCH.name => BRANCH.labels[ep.key as usize],
        Role::Source => "Out",
    };
    format!("{name} {} · {}", ep.key, catalog::type_name(socket))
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
        v_flex()
            .id("flow-inspector")
            .flex_none()
            .w_full()
            .h(px(342.))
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
            .child(
                v_flex()
                    .id(key)
                    .flex_1()
                    .min_h_0()
                    .mt(px(8.))
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .overflow_y_scroll()
                    .child(details.flex_none().mt(px(8.))),
            )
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

    fn inspect_node(&self, node: &Node<Option<Draft>>, cx: &mut Context<Self>) -> Div {
        let id = node.id;
        let group = node.shape == NodeShape::Group;
        let status = self.node_status(id);
        let mut details = v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_1()
                    .justify_between()
                    .child(heading(format!("{} #{}", node.kind, id.0)))
                    .when(node.collapsed, |row| row.child("Collapsed"))
                    .when(!group, |row| row.child(badge(status, cx))),
            )
            .child(frame(self.inspector_frame(node), cx));
        if let Some(parent) = node.parent {
            let parent = self.flow.node(parent).expect("validated parent");
            details = details.child(h_flex().justify_between().child("Parent").child(jump(
                "inspect-parent",
                parent,
                cx,
            )));
        }
        if group {
            let mut children = v_flex();
            let mut count = 0;
            for child in self.flow.nodes().iter().filter(|n| n.parent == Some(id)) {
                count += 1;
                children = children.child(
                    h_flex()
                        .justify_between()
                        .child(jump("inspect-child", child, cx))
                        .when(child.shape != NodeShape::Group, |row| {
                            row.child(badge(self.node_status(child.id), cx))
                        }),
                );
            }
            return details
                .child(field("Children", count.to_string(), cx))
                .child(children);
        }
        let marked = self.has_breakpoint(id);
        details = details.child(
            Button::new(("inspect-breakpoint", id.0))
                .xsmall()
                .selected(marked)
                .label(menu::breakpoint_label(marked))
                .disabled(self.menu.is_some() || self.picker.is_some())
                .on_click(cx.listener(move |host, _: &ClickEvent, window, cx| {
                    host.run(Action::Breakpoint(id), window, cx);
                })),
        );
        if let Some(draft) = &node.data {
            if let Some(text) = draft.text(cx) {
                if node.kind == BRANCH.name {
                    let decision = match condition::decide(&text, &self.branch) {
                        Ok(true) => field("Yes · 0 →", self.branch.clone(), cx),
                        Ok(false) => field("No · 1 →", self.branch.clone(), cx),
                        Err(reason) => field("Decision", reason, cx),
                    };
                    details = details.child(field("Condition", text, cx)).child(decision);
                } else {
                    details = details.child(field("Choice", text, cx));
                }
            } else if let Some(value) = draft.number(cx) {
                details = details.child(field("Output", value.to_string(), cx));
            }
        } else if node.kind == catalog::SIGNAL.name {
            let output = Endpoint {
                node: id,
                role: Role::Source,
                key: 0,
            };
            let value = self.text_at(output, cx).unwrap_or_else(Into::into);
            details = details.child(field("Output", value, cx));
        } else {
            details = details.child(field("Input", self.input_preview(id, cx), cx));
        }
        if status != NodeStatus::Idle
            && let Some(run) = self.trace()
            && let Some(event) = run.events().iter().rev().find(|event| event.node == id)
        {
            details = details.child(field(
                "Latest",
                format!("{} · {}", event.step, event.detail),
                cx,
            ));
        }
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
            details = details.child(row);
        }
        details
    }

    // Resolve through relays exactly as the card readouts do. In particular an inactive
    // Branch port must never display the active port's value on its wire.
    fn input_preview(&self, target: NodeId, cx: &App) -> SharedString {
        let Some(from) = self.source(target) else {
            return "Disconnected".into();
        };
        match self.flow.handle(from).expect("validated source").socket {
            NUMBER => self.number_at(from, cx).map(|n| n.to_string().into()),
            _ => self.text_at(from, cx),
        }
        .unwrap_or_else(Into::into)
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
            .child(field("Preview", self.input_preview(target.node, cx), cx));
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
                );
        }
        details
    }
}
