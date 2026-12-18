use super::*;
use catalog::{CATALOG, Spec, type_name};
use gpui_kit::base::input::{Enter, Escape, MoveDown, MoveUp};
use gpui_kit::component::input::Input;
use library::{Card, Presets};

pub(super) fn matching_specs(query: &str) -> impl Iterator<Item = &'static Spec> {
    CATALOG
        .iter()
        .copied()
        .filter(move |spec| query.is_empty() || spec.name.to_lowercase().contains(query))
}

struct Choice {
    card: Card,
    name: SharedString,
    socket: Socket,
    hint: &'static str,
    port: Option<Handle>,
}

pub struct Picker {
    base: Revision,
    scope: Option<NodeId>,
    position: Vec2,
    wire: Option<Wire>,
    input: Entity<InputState>,
    choices: Vec<Choice>,
    unfiltered_rows: usize,
    selected: usize,
    scroll: ScrollHandle,
}

impl Picker {
    pub fn pending_wire(&self, revision: Revision) -> Option<(Wire, Vec2)> {
        (self.base == revision).then_some((self.wire?, self.position))
    }

    fn filter(&mut self, flow: &Document, presets: &Presets, query: &str) {
        self.selected = 0;
        self.scroll.scroll_to_item(0);
        self.choices.clear();
        let fixed = match self.wire {
            Some(wire) => {
                let Some(port) = flow.handle(wire.fixed) else {
                    return;
                };
                Some(port)
            }
            None => None,
        };
        let query = query.trim().to_lowercase();
        let builtins = matching_specs(&query)
            .map(|spec| (Card::BuiltIn(spec), spec, SharedString::from(spec.name)));
        let saved = presets
            .matching(&query)
            .map(|row| (Card::Preset(row.key), row.spec, row.name.clone()));
        for (card, spec, name) in builtins.chain(saved) {
            if let Some(fixed) = fixed {
                for (&port, &hint) in spec.ports.iter().zip(spec.labels) {
                    if port.role != fixed.role && fixed.socket.accepts(port.socket) {
                        self.choices.push(Choice {
                            card,
                            name: name.clone(),
                            socket: port.socket,
                            hint,
                            port: Some(port),
                        });
                    }
                }
            } else {
                let socket = spec.ports[0].socket;
                self.choices.push(Choice {
                    card,
                    name,
                    socket,
                    hint: type_name(socket),
                    port: None,
                });
            }
        }
    }
}

impl Example {
    pub fn open_picker(
        &mut self,
        base: Revision,
        position: Vec2,
        wire: Option<Wire>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if base != self.flow.revision() {
            return;
        }
        self.state.cancel();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Find a node…"));
        cx.subscribe(&input, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change)
                && let Some(picker) = &mut this.picker
            {
                picker.filter(&this.flow, &this.presets, &input.read(cx).value());
                cx.notify();
            }
        })
        .detach();
        input.update(cx, |input, cx| input.focus(window, cx));
        let mut picker = Picker {
            base,
            scope: self.scope(),
            position,
            wire,
            input,
            choices: Vec::new(),
            unfiltered_rows: 0,
            selected: 0,
            scroll: ScrollHandle::new(),
        };
        picker.filter(&self.flow, &self.presets, "");
        picker.unfiltered_rows = picker.choices.len().max(1);
        self.picker = Some(picker);
        cx.notify();
    }

    pub fn close_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.picker = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub fn picker_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        let len = picker.choices.len();
        match key {
            "escape" => self.close_picker(window, cx),
            "enter" => {
                let ix = picker.selected;
                self.choose(ix, window, cx);
            }
            "down" | "up" if len > 0 => {
                let step = if key == "down" { 1 } else { len - 1 };
                picker.selected = (picker.selected + step) % len;
                picker.scroll.scroll_to_item(picker.selected);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn choose(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picker) = self.picker.as_ref() else {
            return;
        };
        let Some(choice) = picker.choices.get(ix) else {
            return;
        };
        let (base, scope, point) = (picker.base, picker.scope, picker.position);
        let (card, wire) = (choice.card, picker.wire.zip(choice.port));
        self.close_picker(window, cx);
        if self.scope() == scope {
            self.status = message(self.insert_card(base, card, point, wire, window, cx));
        }
    }

    /// The picker and library commit the same card, optionally attaching a named port.
    pub(super) fn insert_card(
        &mut self,
        base: Revision,
        card: Card,
        point: Vec2,
        wire: Option<(Wire, Handle)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<&'static str, String> {
        if base != self.flow.revision() {
            return Err("Declined: StaleRevision".into());
        }
        if self.locked && wire.is_some() {
            return Err("Connection declined by host".into());
        }
        let next = self.next_id.checked_add(1).ok_or("No free identifiers")?;
        let id = NodeId(self.next_id);
        let size = match card {
            Card::BuiltIn(spec) => spec.size,
            Card::Preset(key) => {
                self.presets
                    .catalog
                    .get(key)
                    .ok_or("Preset no longer available")?
                    .size
            }
        };
        let mut position = point - size * 0.5;
        let mut attachment = None;
        if let Some((wire, port)) = wire {
            let ep = Endpoint {
                node: id,
                role: port.role,
                key: port.key,
            };
            let connection = match port.role {
                Role::Target => Connection {
                    source: wire.fixed,
                    target: ep,
                },
                Role::Source => Connection {
                    source: ep,
                    target: wire.fixed,
                },
            };
            position = point
                - Vec2::new(
                    if port.role == Role::Target {
                        0.
                    } else {
                        size.x
                    },
                    port.offset * size.y,
                );
            attachment = Some(match wire.edge {
                Some(edge) => Attachment::Reconnect { edge, connection },
                None => Attachment::New(Edge {
                    id: EdgeId(self.next_id),
                    connection,
                    data: (),
                }),
            });
        }
        // Keep the new header reachable for a drop near the edge of the pane.
        let pane = pane_size(window);
        let local = self.state.screen(position);
        let size = size * self.state.zoom();
        let fit = |v: f32, limit: f32| v.clamp(8., (limit - 8.).max(8.));
        let origin = self.state.world(Vec2::new(
            fit(local.x, pane.x - size.x),
            fit(local.y, pane.y - size.y),
        ));
        let origin = self.local_position(origin);
        let parent = self.scope();
        let node = match card {
            Card::BuiltIn(spec) => {
                let mut node = spec.create(id, origin, window, cx);
                node.parent = parent;
                node
            }
            Card::Preset(key) => self
                .presets
                .catalog
                .instantiate(key, id, parent, origin)
                .map_err(|err| format!("Cannot insert preset: {err:?}"))?
                .map_data(|data| data.map(|value| Draft::new(value, window, cx))),
        };
        self.history
            .insert(&mut self.flow, base, node, attachment)
            .map_err(|err| format!("Declined: {err:?}"))?;
        self.next_id = next;
        self.reconcile_edit();
        self.state
            .select_nodes(self.projection.view(&self.flow), [id]);
        window.focus(&self.focus, cx);
        Ok(if wire.is_some() {
            "Added and connected"
        } else {
            "Node added"
        })
    }

    pub fn picker_overlay(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let picker = self.picker.as_ref().expect("picker open");
        let point = self.state.screen(picker.position);
        let pane = pane_size(window);
        let width = 244.;
        let left = match picker.wire.map(|w| w.fixed.role) {
            Some(Role::Target) => point.x - width - 10.,
            Some(Role::Source) => point.x + 10.,
            None => point.x,
        };
        let x = left.clamp(0., (pane.x - width).max(0.));
        // A wire offers one row per compatible port, not one per spec. Keep the
        // field still while filtering, and scroll only the rows in short panes.
        let header = 88.;
        let height = header + 36. * picker.unfiltered_rows as f32;
        let y = point.y.clamp(0., (pane.y - height).max(0.));
        let heading = if let Some(fixed) = picker.wire.and_then(|w| self.flow.handle(w.fixed)) {
            format!(
                "{} · {}",
                if fixed.role == Role::Source {
                    "Connect to"
                } else {
                    "Connect from"
                },
                type_name(fixed.socket)
            )
        } else {
            "Add node".to_string()
        };
        let menu = v_flex()
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(width))
            .p_2()
            .gap_1()
            .rounded_lg()
            .bg(cx.theme().background)
            .border_1()
            .border_color(cx.theme().border)
            .shadow_lg()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            // The Kit input binds these keys before raw key events reach the editor.
            .capture_action(cx.listener(|this, _: &Enter, w, cx| this.picker_key("enter", w, cx)))
            .capture_action(cx.listener(|this, _: &Escape, w, cx| this.picker_key("escape", w, cx)))
            .capture_action(cx.listener(|this, _: &MoveUp, w, cx| this.picker_key("up", w, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, w, cx| this.picker_key("down", w, cx)))
            .child(
                div()
                    .px_1()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(heading),
            )
            .child(Input::new(&picker.input).small().aria_label("Find a node"));
        let mut rows = v_flex()
            .id("gc-flow-picker-rows")
            .max_h(px((pane.y - header).max(32.)))
            .gap_1()
            .overflow_y_scroll()
            .track_scroll(&picker.scroll);
        if picker.choices.is_empty() {
            rows = rows.child(
                div()
                    .p_2()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("No matching nodes"),
            );
        }
        for (ix, choice) in picker.choices.iter().enumerate() {
            let muted = cx.theme().muted;
            let color = self.socket_color(choice.socket, cx);
            rows = rows.child(
                h_flex()
                    .id(("choice", ix))
                    .flex_none()
                    .h(px(32.))
                    .items_center()
                    .gap_2()
                    .px_2()
                    .rounded_md()
                    .cursor_pointer()
                    .when(ix == picker.selected, |row| row.bg(muted))
                    .hover(move |s| s.bg(muted))
                    .child(div().size(px(8.)).rounded_full().bg(color))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .child(choice.name.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(choice.hint),
                    )
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                        this.choose(ix, window, cx)
                    })),
            );
        }
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    this.close_picker(window, cx);
                    cx.stop_propagation();
                }),
            )
            .child(menu.child(rows))
    }
}
