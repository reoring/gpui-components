use super::*;
use gc_flow::{
    Attachment, Connection, Edge, EdgeId, Endpoint, FlowError, Revision, Role as PortRole, Socket,
    Wire,
};
use gpui_kit::assets::IconName;
use gpui_kit::base::input::{Enter, Escape, IndentInline, MoveDown, MoveUp, OutdentInline};
use gpui_kit::component::{
    Icon, Sizable as _,
    input::{Input, InputEvent},
    scroll::ScrollableElement as _,
};
use graph::Spec;
use host::{EditError, map_corner};

#[derive(Clone, Copy)]
struct Target {
    sheet: usize,
    base: Revision,
    position: Vec2,
    wire: Option<(Wire, Socket)>,
}

#[derive(Clone, Copy)]
struct Choice {
    spec: &'static Spec,
    hint: &'static str,
    socket: Socket,
    key: Option<u32>,
}

pub(super) struct Palette {
    target: Target,
    input: Entity<InputState>,
    choices: Vec<Choice>,
    unfiltered_rows: usize,
    selected: usize,
    scroll: ScrollHandle,
}

fn contains(text: &str, term: &str) -> bool {
    text.as_bytes()
        .windows(term.len())
        .any(|part| part.eq_ignore_ascii_case(term.as_bytes()))
}

fn filter(rows: &mut Vec<Choice>, fixed: Option<(PortRole, Socket)>, query: &str) {
    rows.clear();
    let query = query.trim();
    for spec in graph::SPECS {
        if !query.split_whitespace().all(|term| {
            contains(spec.name, term)
                || contains(spec.category, term)
                || spec
                    .inputs
                    .iter()
                    .chain(spec.outputs)
                    .any(|&(name, socket)| {
                        contains(name, term) || contains(graph::socket_name(socket), term)
                    })
        }) {
            continue;
        }
        if let Some((role, fixed)) = fixed {
            let ports = match role {
                PortRole::Source => spec.inputs,
                PortRole::Target => spec.outputs,
            };
            // Enumerate before checking compatibility: keys are role-local ordinals.
            for (key, &(hint, socket)) in ports.iter().enumerate() {
                if fixed.accepts(socket) {
                    rows.push(Choice {
                        spec,
                        hint,
                        socket,
                        key: Some(key as u32),
                    });
                }
            }
        } else {
            let &(_, socket) = spec
                .outputs
                .first()
                .or_else(|| spec.inputs.first())
                .expect("Studio node has a port");
            rows.push(Choice {
                spec,
                hint: spec.category,
                socket,
                key: None,
            });
        }
    }
    // Keep catalog order within each rank, including first/last frame on a wire.
    if !query.is_empty() {
        rows.sort_by_key(|row| {
            if row.spec.name.eq_ignore_ascii_case(query) {
                0
            } else if contains(row.spec.name, query) {
                1
            } else if contains(row.hint, query) {
                2
            } else {
                3
            }
        });
    }
}

impl Palette {
    pub(super) fn pending_wire(&self, revision: Revision) -> Option<(Wire, Vec2)> {
        (self.target.base == revision).then_some((self.target.wire?.0, self.target.position))
    }

    fn search(&mut self, query: &str) {
        let fixed = self
            .target
            .wire
            .map(|(wire, socket)| (wire.fixed.role, socket));
        filter(&mut self.choices, fixed, query);
        self.selected = 0;
        self.scroll.scroll_to_item(0);
    }
}

const MARGIN: Vec2 = Vec2::new(8., 68.);
const ROW: f32 = 35.;
const FRAME: f32 = 118.; // Border, padding, heading, search, footer and three gaps.

/// Two overlapping rectangles of unobstructed pane: left of the map, or above it.
#[derive(Clone, Copy)]
struct Space {
    limit: Vec2,
    map: Option<Vec2>,
}

impl Space {
    fn new(pane: Vec2, minimap: bool) -> Self {
        Self {
            limit: pane - MARGIN,
            map: minimap.then(|| map_corner(pane) - Vec2::new(8., 8.)),
        }
    }

    /// Prefer the current scale, then the shortest displacement of the requested anchor.
    fn place(self, at: Vec2, anchor: Vec2, size: Vec2, zoom: f32) -> (Vec2, f32) {
        let fit = |limit: Vec2| {
            let room = limit - MARGIN;
            let scale = zoom.min(room.x / size.x).min(room.y / size.y);
            let desired = at - anchor * scale;
            let last = limit - size * scale;
            let origin = Vec2::new(
                desired.x.clamp(MARGIN.x, last.x.max(MARGIN.x)),
                desired.y.clamp(MARGIN.y, last.y.max(MARGIN.y)),
            );
            (origin, scale, (origin - desired).length())
        };
        let Some(map) = self.map else {
            let (origin, scale, _) = fit(self.limit);
            return (origin, scale);
        };
        let left = fit(Vec2::new(map.x, self.limit.y));
        let above = fit(Vec2::new(self.limit.x, map.y));
        if above.1 > left.1 || (above.1 == left.1 && above.2 < left.2) {
            (above.0, above.1)
        } else {
            (left.0, left.1)
        }
    }

    fn menu(self, point: Vec2, fixed: Option<PortRole>, rows: usize) -> (Vec2, Vec2) {
        // Size against the full list so filtering never moves the search field.
        let width = 370_f32.min(self.map.unwrap_or(self.limit).x - MARGIN.x);
        let capacity = ((self.limit.y - MARGIN.y - FRAME) / ROW)
            .floor()
            .clamp(1., 8.);
        let size = Vec2::new(width, FRAME + ROW * (rows.max(1) as f32).min(capacity));
        // Keep the loose end visible, flipping the menu when the preferred side is full.
        let x = match fixed {
            Some(role) => {
                let left = point.x - MARGIN.x;
                let right = self.limit.x - point.x;
                let fits = width + 12.;
                if (left >= fits && role == PortRole::Target) || (right < fits && left > right) {
                    fits
                } else {
                    -12.
                }
            }
            None => width * 0.5,
        };
        let (origin, _) = self.place(point, Vec2::new(x, 56.), size, 1.);
        (origin, size)
    }
}

impl Sheet {
    fn insert(
        &mut self,
        target: Target,
        choice: Choice,
        space: Space,
        window: &mut Window,
        cx: &mut Context<Studio>,
    ) -> Result<(), EditError> {
        if target.base != self.flow.revision() {
            return Err(FlowError::StaleRevision.into());
        }
        let new_edge = target.wire.is_some_and(|(wire, _)| wire.edge.is_none());
        let next = self.next_after(1 + u64::from(new_edge))?;
        let id = NodeId(self.next_id);
        let mut node = graph::create(choice.spec, id, target.position, target.sheet, window, cx);
        let mut anchor = node.size * 0.5;
        let attachment = if let Some((wire, _)) = target.wire {
            let port = node
                .handles
                .iter()
                .find(|h| h.role != wire.fixed.role && Some(h.key) == choice.key)
                .ok_or(FlowError::InvalidAttachment(id))?;
            let endpoint = Endpoint {
                node: id,
                role: port.role,
                key: port.key,
            };
            let (source, target, x) = match port.role {
                PortRole::Source => (endpoint, wire.fixed, node.size.x),
                PortRole::Target => (wire.fixed, endpoint, 0.),
            };
            anchor = Vec2::new(x, port.offset * node.size.y);
            let connection = Connection { source, target };
            Some(match wire.edge {
                Some(edge) => Attachment::Reconnect { edge, connection },
                None => Attachment::New(Edge {
                    id: EdgeId(next - 1),
                    connection,
                    data: (),
                }),
            })
        } else {
            None
        };
        let point = self.state.screen(target.position);
        let (origin, zoom) = space.place(point, anchor, node.size, self.state.zoom());
        // For oversized cards zoom out about the drop, but only after the edit succeeds.
        node.position = target.position + (origin - point) * zoom.recip();
        self.history
            .insert(&mut self.flow, target.base, node, attachment)?;
        self.next_id = next;
        self.state.zoom_at(point, zoom);
        self.state.select_nodes(&self.flow, [id]);
        Ok(())
    }
}

impl Studio {
    pub(super) fn open_palette(
        &mut self,
        base: Revision,
        position: Vec2,
        wire: Option<Wire>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let flow = &self.sheet().flow;
        if base != flow.revision() {
            return;
        }
        let wire = match wire {
            Some(wire) => {
                let Some(port) = flow.handle(wire.fixed) else {
                    return;
                };
                Some((wire, port.socket))
            }
            None => None,
        };
        self.sheet_mut().state.cancel();
        let input = cx
            .new(|cx| InputState::new(window, cx).placeholder("Search nodes, categories or ports"));
        cx.subscribe(&input, |host, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change)
                && let Some(palette) = &mut host.palette
                && palette.input.entity_id() == input.entity_id()
            {
                palette.search(&input.read(cx).value());
                cx.notify();
            }
        })
        .detach();
        input.update(cx, |input, cx| input.focus(window, cx));
        let mut palette = Palette {
            target: Target {
                sheet: self.active,
                base,
                position,
                wire,
            },
            input,
            choices: Vec::new(),
            unfiltered_rows: 0,
            selected: 0,
            scroll: ScrollHandle::new(),
        };
        palette.search("");
        palette.unfiltered_rows = palette.choices.len();
        self.palette = Some(palette);
        cx.notify();
    }

    pub(super) fn palette_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(palette) = &mut self.palette else {
            return;
        };
        let len = palette.choices.len();
        match key {
            "escape" => self.cancel_interaction(window, cx),
            "enter" => {
                let ix = palette.selected;
                self.choose(ix, window, cx);
            }
            "down" | "up" => {
                if len > 0 {
                    let step = if key == "down" { 1 } else { len - 1 };
                    palette.selected = (palette.selected + step) % len;
                    palette.scroll.scroll_to_item(palette.selected);
                    cx.notify();
                }
            }
            "tab" => (),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn choose(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(palette) = &self.palette else { return };
        let Some(&choice) = palette.choices.get(ix) else {
            return;
        };
        let target = palette.target;
        self.cancel_interaction(window, cx);
        if self.active == target.sheet {
            let space = Space::new(self.pane_size(window), self.minimap);
            let result = self.sheet_mut().insert(target, choice, space, window, cx);
            self.reconcile(result, cx);
        }
    }

    pub(super) fn palette_overlay(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let palette = self.palette.as_ref().expect("open palette");
        let point = self.sheet().state.screen(palette.target.position);
        let fixed = palette.target.wire.map(|(wire, _)| wire.fixed.role);
        let space = Space::new(self.pane_size(window), self.minimap);
        let (origin, size) = space.menu(point, fixed, palette.unfiltered_rows);
        let len = palette.choices.len();
        let dot = |socket| {
            div()
                .size(px(8.))
                .flex_none()
                .rounded_full()
                .bg(graph::color(socket))
        };
        let title = h_flex()
            .h(px(20.))
            .gap(px(8.))
            .px(px(4.))
            .child(
                Icon::new(IconName::SquarePlus)
                    .with_size(px(16.))
                    .text_color(rgb(0x63b6f5)),
            )
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Add node"))
            .child(div().flex_1())
            .when_some(palette.target.wire, |row, (wire, socket)| {
                let direction = if wire.fixed.role == PortRole::Source {
                    "input"
                } else {
                    "output"
                };
                row.child(dot(socket)).child(
                    div()
                        .text_size(px(13.))
                        .text_color(rgb(0xc5c8cb))
                        .child(format!("{} {direction}", graph::socket_name(socket))),
                )
            });
        let mut rows = v_flex()
            .id("studio.palette.results")
            .role(Role::ListBox)
            .aria_label("Available nodes")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&palette.scroll);
        if len == 0 {
            rows = rows.child(
                div()
                    .text_center()
                    .text_size(px(14.))
                    .line_height(px(ROW))
                    .text_color(rgb(MUTED))
                    .child("No matching nodes"),
            );
        }
        for (ix, choice) in palette.choices.iter().enumerate() {
            let selected = ix == palette.selected;
            rows = rows.child(
                h_flex()
                    .id((choice.spec.name, choice.key.unwrap_or_default() as usize))
                    .role(Role::ListBoxOption)
                    .aria_label(choice.spec.name)
                    .aria_description(choice.hint)
                    .aria_selected(selected)
                    .flex_none()
                    .h(px(ROW))
                    .gap(px(10.))
                    .pl(px(10.))
                    .pr(px(16.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .text_size(px(14.))
                    .when(selected, |row| {
                        row.bg(rgb(0x214865)).text_color(rgb(0xffffff))
                    })
                    .when(!selected, |row| row.hover(|s| s.bg(rgb(0x343638))))
                    .child(dot(choice.socket))
                    .child(div().flex_1().min_w_0().truncate().child(choice.spec.name))
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(12.))
                            .text_color(rgb(if selected { 0xc4e4ff } else { MUTED }))
                            .child(choice.hint),
                    )
                    .on_click(cx.listener(move |host, _: &ClickEvent, window, cx| {
                        host.choose(ix, window, cx);
                        cx.stop_propagation();
                    })),
            );
        }
        let menu = v_flex()
            .id("studio.palette")
            .role(Role::Dialog)
            .aria_label("Add node")
            .absolute()
            .left(px(RAIL + origin.x))
            .top(px(TOP + origin.y))
            .w(px(size.x))
            .p(px(10.))
            .gap(px(8.))
            .rounded(px(12.))
            .border_1()
            .border_color(rgb(0x505255))
            .bg(rgb(0x202224))
            .shadow_lg()
            .occlude()
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            // Kit dispatches input actions before raw keys. Keep Tab in the single field.
            .capture_action(cx.listener(|host, action: &Enter, w, cx| {
                if action.secondary {
                    cx.stop_propagation();
                } else {
                    host.palette_key("enter", w, cx);
                }
            }))
            .capture_action(
                cx.listener(|host, _: &Escape, w, cx| host.palette_key("escape", w, cx)),
            )
            .capture_action(cx.listener(|host, _: &MoveUp, w, cx| host.palette_key("up", w, cx)))
            .capture_action(
                cx.listener(|host, _: &MoveDown, w, cx| host.palette_key("down", w, cx)),
            )
            .capture_action(|_: &IndentInline, _, cx| cx.stop_propagation())
            .capture_action(|_: &OutdentInline, _, cx| cx.stop_propagation())
            .child(title)
            .child(
                Input::new(&palette.input)
                    .aria_label("Search nodes, categories or ports")
                    .small()
                    .cleanable(true)
                    .min_h(px(34.))
                    .max_h(px(34.))
                    .text_size(px(14.))
                    .rounded(px(7.))
                    .bg(rgb(BASE))
                    .prefix(
                        Icon::new(IconName::Search)
                            .with_size(px(16.))
                            .text_color(rgb(MUTED)),
                    ),
            )
            .child(
                div()
                    .relative()
                    .h(px((ROW * len.max(1) as f32).min(size.y - FRAME)))
                    .child(rows)
                    .vertical_scrollbar(&palette.scroll),
            )
            .child(
                h_flex()
                    .h(px(18.))
                    .px(px(4.))
                    .justify_between()
                    .text_size(px(12.))
                    .text_color(rgb(MUTED))
                    .child("↑ ↓  Select      Enter  Add      Esc  Cancel")
                    .when(len != 0, |row| {
                        row.child(format!("{} / {len}", palette.selected + 1))
                    }),
            );
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x00000026))
            .on_any_mouse_down(cx.listener(|host, _: &MouseDownEvent, window, cx| {
                host.cancel_interaction(window, cx);
                cx.stop_propagation();
            }))
            .child(menu)
    }
}

#[cfg(test)]
mod tests {
    use super::{Choice, FRAME, MARGIN, ROW, Space, filter, map_corner};
    use crate::graph::SPECS;
    use gc_flow::{Role, Socket, Vec2};

    fn output(name: &str) -> Socket {
        SPECS.iter().find(|spec| spec.name == name).unwrap().outputs[0].1
    }

    fn names(choices: &[Choice]) -> Vec<&'static str> {
        choices.iter().map(|c| c.spec.name).collect()
    }

    #[test]
    fn search_discovers_nodes_by_name_category_and_both_sides_of_a_socket() {
        let mut rows = Vec::new();
        filter(&mut rows, None, "  bASicScheduler  ");
        assert_eq!(names(&rows), ["BasicScheduler"]);
        filter(&mut rows, None, "video");
        assert!(names(&rows).contains(&"Video Output"));
        assert!(names(&rows).contains(&"Assemble Video"));
        filter(&mut rows, None, "SAMPLING sigmas");
        assert!(names(&rows).contains(&"BasicScheduler"));
        filter(&mut rows, None, "CLIP");
        assert!(names(&rows).contains(&"Load Text Encoder"));
        assert!(names(&rows).contains(&"Vista H3 Image to Video"));
        filter(&mut rows, None, "nonexistent");
        assert!(rows.is_empty());
    }

    #[test]
    fn loose_wires_keep_direction_and_each_compatible_port_key() {
        let mut rows = Vec::new();
        let clip = output("Load Text Encoder");
        filter(&mut rows, Some((Role::Source, clip)), "");
        assert!(names(&rows).contains(&"Vista H3 Image to Video"));
        assert!(!names(&rows).contains(&"Load Text Encoder"));
        filter(&mut rows, Some((Role::Target, clip)), "");
        assert!(names(&rows).contains(&"Load Text Encoder"));
        assert!(!names(&rows).contains(&"Vista H3 Image to Video"));
        let image = Some((Role::Source, output("Load Image")));
        filter(&mut rows, image, "Vista");
        let ports: Vec<_> = rows.iter().map(|row| (row.hint, row.key)).collect();
        assert_eq!(ports, [("first_frame", Some(2)), ("last_frame", Some(3))]);
        filter(&mut rows, image, "last_frame");
        assert_eq!(rows[0].key, Some(3));
    }

    #[test]
    fn menu_and_large_cards_stay_clear_of_chrome_and_minimap_at_either_window_size() {
        for pane in [Vec2::new(594., 548.), Vec2::new(1138., 1176.)] {
            let space = Space::new(pane, true);
            let corner = map_corner(pane);
            let visible = |origin: Vec2, size: Vec2| {
                let end = origin + size;
                assert!(origin.x >= MARGIN.x && origin.y >= MARGIN.y);
                assert!(end.x <= pane.x && end.y <= pane.y - 67.);
                assert!(end.x <= corner.x || end.y <= corner.y);
            };
            for point in [Vec2::ZERO, pane * 0.5, pane] {
                let (origin, menu) = space.menu(point, None, 16);
                assert!(menu.y >= FRAME + ROW);
                visible(origin, menu);
                let size = Vec2::new(373., 353.);
                let (origin, zoom) = space.place(point, size * 0.5, size, 2.);
                visible(origin, size * zoom);
            }
        }
    }

    #[test]
    fn an_unobstructed_drop_keeps_the_requested_center_or_socket_under_the_pointer() {
        let space = Space::new(Vec2::new(1138., 1176.), true);
        let point = Vec2::new(520., 383.);
        let size = Vec2::new(373., 218.);
        for anchor in [size * 0.5, Vec2::new(0., 79.), Vec2::new(size.x, 54.)] {
            let (origin, zoom) = space.place(point, anchor, size, 0.81);
            assert_eq!(zoom, 0.81);
            assert!((origin + anchor * zoom - point).length() < 0.001);
        }
    }
}
