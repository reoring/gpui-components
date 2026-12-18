//! Native GPUI Kit surface for a [`Flow`]: registered node bodies in projected cards, group
//! frames, typed relay pills, selection, resize grips, typed sockets, routed and pickable
//! wires, a selection rectangle, an overview map and a dot grid, clipped to a pane that fills
//! its parent. Group frames paint behind wires; only their header band and grip take presses.
//! A card folds to its title row with a disclosure chevron; a folded card builds no body or
//! grip and its whole face drags. A secondary press reports its frontmost owner to the host.
//!
//! Every frame registers fresh listeners. They read the host's state and the pane bounds
//! captured in this frame's prepaint at event time, so no listener keeps a stale document,
//! viewport or pane. The only state kept across frames is the wire under the pointer.

use std::{cell::Cell, rc::Rc};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, BorderStyle, Bounds, BoxShadow, ClickEvent, ContentMask, Corners, CursorStyle,
    DispatchPhase, Div, Entity, FocusHandle, FontWeight, Hsla, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, Point, ScrollDelta, ScrollEvent,
    SharedString, Window, canvas, div, fill, hsla, point, px, quad, size,
};

use crate::{
    Connection, Edge, EdgeId, EdgePath, EdgeRouter, Edit, EditRequest, Endpoint, Flow, FlowState,
    HANDLE_RADIUS, HEADER_HEIGHT, MenuTarget, MiniMap, Node, NodeId, NodeRegistry, NodeShape,
    NodeStatus, Press, Preview, Rect, Role, Segment, Socket, Vec2,
};

/// Grid pitch in world units, doubled until dots are at least `MIN_GAP` logical px apart.
const GRID: f32 = 24.;
const MIN_GAP: f32 = 18.;
/// Overview size and its inset from the pane's lower right corner, in logical px.
const MAP: Vec2 = Vec2::new(184., 124.);
const MAP_INSET: f32 = 12.;
/// Wire picking distance in logical px, independent of zoom.
const PICK: f32 = 7.;
/// Half the square that accepts a socket press, in logical px. The visible dot stays
/// `HANDLE_RADIUS`.
const SOCKET_HIT: f32 = 10.;
/// A relay's socket targets reach this far into its pill, in logical px; the rest of the
/// pill is its grab area, at least `RELAY_GRAB` logical px tall at any zoom.
const RELAY_INSET: f32 = 3.;
const RELAY_GRAB: f32 = 20.;
/// A relay's socket dot radius in logical px, smaller than a card's so the pill stays visible.
const RELAY_DOT: f32 = 4.5;

/// Implement on the view that owns one document and one view of it.
pub trait FlowHost: Sized + 'static {
    type N: 'static;
    type E: 'static;

    fn flow(&self) -> (&Flow<Self::N, Self::E>, &FlowState);
    fn flow_mut(&mut self) -> (&Flow<Self::N, Self::E>, &mut FlowState);
    /// Called after the view borrow is released. Accept with `Flow::apply` or drop it.
    fn request(&mut self, request: EditRequest, window: &mut Window, cx: &mut Context<Self>);
    /// Titles and bodies by node kind, registered once at construction.
    fn registry(&self) -> &NodeRegistry<Self>;
    /// The route of a committed edge, or of a connection preview when `edge` is `None`.
    fn router(&self, edge: Option<&Edge<Self::E>>) -> &dyn EdgeRouter;
    /// Optional accepted world geometry, valid only for the current document and routes.
    /// Return `None` during a geometry preview or if the routing policy changed.
    fn scene(&self) -> Option<&crate::Scene> {
        None
    }
    /// Taken by presses on the background, wires, headers, handles, grips and overview, so
    /// keys such as Delete and Escape reach the host. Bodies keep their own focus.
    fn focus_handle(&self) -> &FocusHandle;
    /// The colour of a data type: its sockets, the wires it carries and a live preview.
    fn socket_color(&self, socket: Socket, cx: &App) -> Hsla;
    /// A double-click on a wire at a world point, instead of selecting it. Split it with a
    /// relay or ignore it.
    fn reroute(&mut self, edge: EdgeId, world: Vec2, window: &mut Window, cx: &mut Context<Self>);
    /// A secondary press on the frontmost owner at a world point: a card's header or folded
    /// face, grip or socket, a group's header or grip, a relay, a wire, or the bare pane.
    /// Card bodies keep their own menus; the overview and a running gesture report nothing.
    fn context_menu(
        &mut self,
        target: MenuTarget,
        world: Vec2,
        window: &mut Window,
        cx: &mut Context<Self>,
    );
    /// Host-owned debug state, independent of selection and the saved graph.
    fn has_breakpoint(&self, _: NodeId) -> bool {
        false
    }
    /// Status supplied by a host that evaluates its graph.
    fn node_status(&self, _: NodeId) -> NodeStatus {
        NodeStatus::Idle
    }
    /// Progress along a committed path from source (0) to target (1).
    fn wire_progress(&self, _: EdgeId) -> Option<f32> {
        None
    }
    /// Pin a loose end in world coordinates while the host offers compatible nodes.
    fn pending_wire(&self) -> Option<(crate::Wire, Vec2)> {
        None
    }
}

#[derive(Clone, Copy)]
struct Look {
    pane: Hsla,
    card: Hsla,
    header: Hsla,
    chosen: Hsla,
    border: Hsla,
    ink: Hsla,
    dot: Hsla,
    edge: Hsla,
    accent: Hsla,
    danger: Hsla,
    group: Hsla,
    group_header: Hsla,
    group_chosen: Hsla,
    group_border: Hsla,
    shade: f32,
}

impl Look {
    fn new(cx: &App) -> Self {
        let theme = cx.theme();
        let dark = theme.is_dark();
        let header = theme.background.blend(theme.muted.opacity(0.6));
        let tint = |light: f32, deep: f32| theme.primary.opacity(if dark { deep } else { light });
        Self {
            pane: theme.background.blend(theme.muted.opacity(0.45)),
            card: theme.background,
            header,
            chosen: header.blend(theme.primary.opacity(if dark { 0.2 } else { 0.1 })),
            border: theme.border,
            ink: theme.foreground,
            dot: theme
                .muted_foreground
                .opacity(if dark { 0.22 } else { 0.3 }),
            edge: theme.muted_foreground.opacity(0.7),
            accent: theme.primary,
            danger: theme.danger,
            group: tint(0.04, 0.06),
            group_header: tint(0.08, 0.12),
            group_chosen: tint(0.14, 0.2),
            group_border: tint(0.24, 0.32),
            shade: if dark { 0.4 } else { 0.08 },
        }
    }
}

/// The glyph alone identifies the state on a relay or a narrow title row.
fn status_mark(status: NodeStatus, zoom: f32, cx: &App) -> Option<(&'static str, Hsla, Icon)> {
    let (label, color, glyph) = match status {
        NodeStatus::Idle => return None,
        NodeStatus::Queued => ("Queued", cx.theme().muted_foreground, IconName::Clock),
        NodeStatus::Paused => ("Paused", cx.theme().warning, IconName::Pause),
        NodeStatus::Retrying => ("Retrying", cx.theme().warning, IconName::RefreshCw),
        NodeStatus::Running => ("Running", cx.theme().info, IconName::Play),
        NodeStatus::Succeeded => ("Success", cx.theme().success, IconName::CircleCheck),
        NodeStatus::Skipped => ("Skipped", cx.theme().muted_foreground, IconName::Minus),
        NodeStatus::Failed => ("Failed", cx.theme().danger, IconName::CircleX),
        NodeStatus::Cancelled => ("Cancelled", cx.theme().warning, IconName::Ban),
    };
    let icon = Icon::new(glyph)
        .with_size(px((14. * zoom).clamp(10., 24.)))
        .text_color(color);
    Some((label, color, icon))
}

/// Pane bounds in window coordinates, written in this frame's prepaint.
type Pane = Rc<Cell<Bounds<Pixels>>>;

fn local(origin: Point<Pixels>, position: Point<Pixels>) -> Vec2 {
    let d = position - origin;
    Vec2::new(f32::from(d.x), f32::from(d.y))
}

fn extent(bounds: Bounds<Pixels>) -> Vec2 {
    Vec2::new(f32::from(bounds.size.width), f32::from(bounds.size.height))
}

fn inside(rect: Rect, at: Vec2) -> bool {
    rect.contains(Rect { min: at, max: at })
}

/// The pane-local area that accepts a socket press. A relay's targets lie outward from its
/// pill so the pill's middle stays grabbable when it is small.
fn socket_hit(shape: NodeShape, role: Role, c: Vec2) -> Rect {
    let (left, right) = match (shape, role) {
        (NodeShape::Reroute, Role::Target) => {
            (c.x - 2. * SOCKET_HIT + RELAY_INSET, c.x + RELAY_INSET)
        }
        (NodeShape::Reroute, Role::Source) => {
            (c.x - RELAY_INSET, c.x + 2. * SOCKET_HIT - RELAY_INSET)
        }
        _ => (c.x - SOCKET_HIT, c.x + SOCKET_HIT),
    };
    Rect {
        min: Vec2::new(left, c.y - SOCKET_HIT),
        max: Vec2::new(right, c.y + SOCKET_HIT),
    }
}

/// A group's header band: the top `HEADER_HEIGHT` world units of its projected frame.
fn group_header(at: Vec2, frame: Vec2, zoom: f32) -> Rect {
    Rect {
        min: at,
        max: at + Vec2::new(frame.x, (HEADER_HEIGHT * zoom).min(frame.y)),
    }
}

/// The lower-right resize target of a projected frame.
fn corner_grip(at: Vec2, frame: Vec2, zoom: f32) -> Rect {
    let max = at + frame;
    let hit = (18. * zoom).clamp(12., 28.);
    Rect {
        min: max - Vec2::new(hit, hit),
        max,
    }
}

/// A relay's grab area: its pill between the socket targets, vertically centred and at
/// least `RELAY_GRAB` logical px tall.
fn relay_grab(at: Vec2, frame: Vec2) -> Rect {
    let (mid, half) = (at.y + frame.y * 0.5, frame.y.max(RELAY_GRAB) * 0.5);
    Rect {
        min: Vec2::new(at.x + RELAY_INSET, mid - half),
        max: Vec2::new(at.x + frame.x - RELAY_INSET, mid + half),
    }
}

/// Whether a projected node takes a press at `p`. A group's interior does not, so the wires
/// and pane beneath it stay pickable.
fn occludes(shape: NodeShape, at: Vec2, frame: Vec2, zoom: f32, p: Vec2) -> bool {
    match shape {
        NodeShape::Card => inside(Rect::new(at, at + frame), p),
        NodeShape::Group => {
            inside(group_header(at, frame, zoom), p) || inside(corner_grip(at, frame, zoom), p)
        }
        NodeShape::Reroute => inside(relay_grab(at, frame), p),
    }
}

/// Stack nested frames above their parent using the document's existing traversal.
fn groups<N, E>(flow: &Flow<N, E>) -> impl Iterator<Item = &Node<N>> {
    flow.parents_first()
        .iter()
        .filter_map(|&id| flow.node(id))
        .filter(|node| node.shape == NodeShape::Group)
}

/// The lower-right resize grip for a card or group, positioned by the caller.
fn grip<H: FlowHost>(
    pane: &Pane,
    id: NodeId,
    selected: bool,
    zoom: f32,
    look: Look,
    cx: &mut Context<H>,
) -> Div {
    let (mark, inset) = ((8. * zoom).clamp(6., 12.), (5. * zoom).clamp(3., 8.));
    let accent = look.accent;
    div()
        .group("gc-flow-grip")
        .cursor(CursorStyle::ResizeUpLeftDownRight)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(on_press(pane, move |_: &H, _, _: &MouseDownEvent| {
                Some(Press::Resize(id))
            })),
        )
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(on_menu(pane, node_menu::<H>(id))),
        )
        .child(
            div()
                .absolute()
                .right(px(inset))
                .bottom(px(inset))
                .size(px(mark))
                .border_r_2()
                .border_b_2()
                .border_color(if selected {
                    accent.opacity(0.75)
                } else {
                    look.edge.opacity(0.55)
                })
                .group_hover("gc-flow-grip", move |style| style.border_color(accent)),
        )
}

/// Select or Shift-toggle a node from its header, group band or relay pill.
fn header_press<H: FlowHost>(
    id: NodeId,
) -> impl Fn(&H, Bounds<Pixels>, &MouseDownEvent) -> Option<Press> + 'static {
    move |_: &H, _: Bounds<Pixels>, e: &MouseDownEvent| {
        Some(if e.modifiers.shift {
            Press::Toggle(id)
        } else {
            Press::Header(id)
        })
    }
}

/// The menu target of a node's header, face, grip, pill or socket.
fn node_menu<H: FlowHost>(id: NodeId) -> impl Fn(&H, Vec2) -> MenuTarget + 'static {
    move |_: &H, _: Vec2| MenuTarget::Node(id)
}

/// Report a secondary press to the host with its owner and the world point under it. The
/// owner always consumes the press, so nothing beneath or around the pane acts on it too;
/// during a gesture it is ignored so the gesture still ends with its own release.
fn on_menu<H: FlowHost, F>(
    pane: &Pane,
    owner: F,
) -> impl Fn(&mut H, &MouseDownEvent, &mut Window, &mut Context<H>) + use<H, F>
where
    F: Fn(&H, Vec2) -> MenuTarget + 'static,
{
    let pane = pane.clone();
    move |host: &mut H, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<H>| {
        cx.stop_propagation();
        let at = local(pane.get().origin, e.position);
        let (_, state) = host.flow();
        if state.active() {
            return;
        }
        let world = state.world(at);
        let target = owner(&*host, at);
        window.focus(host.focus_handle(), cx);
        host.context_menu(target, world, window, cx);
        cx.notify();
    }
}

/// Ask the host to fold or unfold a card from its current document state.
fn toggle_fold<H: FlowHost>(host: &mut H, id: NodeId, window: &mut Window, cx: &mut Context<H>) {
    window.focus(host.focus_handle(), cx);
    let (flow, _) = host.flow();
    let Some(node) = flow.node(id) else {
        return;
    };
    let request = EditRequest {
        base: flow.revision(),
        edit: Edit::Collapse {
            node: id,
            collapsed: !node.collapsed,
        },
    };
    host.request(request, window, cx);
    cx.notify();
}

/// The overview's pane-local frame for a pane of `size`.
fn map_frame(size: Vec2) -> Rect {
    let corner = size - Vec2::new(MAP_INSET, MAP_INSET);
    Rect::new(corner - MAP, corner)
}

/// Whether a pane-local point is covered by the overview. The pane clips the fixed-size
/// frame at its top and left when there isn't room for the entire map.
pub fn over_minimap(pane_size: Vec2, local: Vec2) -> bool {
    local.x >= 0. && local.y >= 0. && inside(map_frame(pane_size), local)
}

/// Focus the flow and give the press its owner. Only the background lets it bubble.
fn on_press<H: FlowHost, F>(
    pane: &Pane,
    owner: F,
) -> impl Fn(&mut H, &MouseDownEvent, &mut Window, &mut Context<H>) + use<H, F>
where
    F: Fn(&H, Bounds<Pixels>, &MouseDownEvent) -> Option<Press> + 'static,
{
    let pane = pane.clone();
    move |host: &mut H, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<H>| {
        let bounds = pane.get();
        window.focus(host.focus_handle(), cx);
        let press = owner(&*host, bounds, e);
        if let Some(press) = press {
            let (flow, state) = host.flow_mut();
            state.press(flow, press, local(bounds.origin, e.position));
        }
        if !matches!(press, Some(Press::Pane | Press::Marquee)) {
            cx.stop_propagation();
        }
        cx.notify();
    }
}

/// The overview transform: frozen while it is dragged, otherwise fitted to the live nodes
/// and the visible viewport inside the overview's pane-local frame.
fn overview<H: FlowHost>(host: &H, pane: Bounds<Pixels>) -> Option<MiniMap> {
    let (flow, state) = host.flow();
    if let Some(map) = state.minimap_drag() {
        return Some(map);
    }
    let size = extent(pane);
    let viewport = Rect::new(state.world(Vec2::ZERO), state.world(size));
    let world = state.bounds(flow).unwrap_or(viewport);
    MiniMap::new(world, viewport, map_frame(size), size)
}

/// The live world route of a committed edge.
fn route<H: FlowHost>(host: &H, edge: &Edge<H::E>) -> Option<EdgePath> {
    let (flow, state) = host.flow();
    let c = edge.connection;
    let a = state.world_anchor(flow, c.source)?;
    let b = state.world_anchor(flow, c.target)?;
    Some(host.router(Some(edge)).route(a, b))
}

/// The topmost wire within `PICK` logical px of a pane-local point. The selected wire is
/// painted last, so it is tested first; the rest in reverse paint order.
fn pick<H: FlowHost>(host: &H, at: Vec2) -> Option<EdgeId> {
    let (flow, state) = host.flow();
    let world = state.world(at);
    let tolerance = PICK / state.zoom();
    let hit = |edge: &Edge<H::E>| route(host, edge).is_some_and(|p| p.hit_test(world, tolerance));
    let edges = flow.edges();
    let selected = state.selected_edge().and_then(|id| flow.edge(id));
    if let Some(edge) = selected
        && hit(edge)
    {
        return Some(edge.id);
    }
    edges
        .iter()
        .rev()
        .find(|&edge| Some(edge.id) != selected.map(|e| e.id) && hit(edge))
        .map(|edge| edge.id)
}

/// The wire a press on the bare pane would select, or `None` while the pointer is over a
/// card, relay, group header or grip, socket or the overview, which occlude the wires
/// beneath them. A group's interior does not.
fn hover_target<H: FlowHost>(host: &H, pane: Bounds<Pixels>, p: Vec2) -> Option<EdgeId> {
    let (flow, state) = host.flow();
    if state.active() || over_minimap(extent(pane), p) {
        return None;
    }
    let zoom = state.zoom();
    for node in flow.nodes() {
        let at = state.screen(state.position(flow, node));
        if occludes(node.shape, at, state.size(flow, node) * zoom, zoom, p) {
            return None;
        }
        for handle in &node.handles {
            let ep = Endpoint {
                node: node.id,
                role: handle.role,
                key: handle.key,
            };
            let near = |c: Vec2| inside(socket_hit(node.shape, handle.role, c), p);
            if state.anchor(flow, ep).is_some_and(near) {
                return None;
            }
        }
    }
    pick(host, p)
}

/// A wire takes its source's type, or its target's when the source accepts any type.
fn wire_color<H: FlowHost>(host: &H, c: Connection, cx: &App) -> Hsla {
    let (flow, _) = host.flow();
    let socket = |ep| flow.handle(ep).map(|h| h.socket);
    let socket = match socket(c.source) {
        Some(s) if s.0 != 0 => s,
        _ => socket(c.target).unwrap_or_default(),
    };
    host.socket_color(socket, cx)
}

/// The live connection, its displayed candidate and, when an existing wire is moving, the
/// end it left. Hovering that end again reads as neutral: releasing there changes nothing.
fn live<H: FlowHost>(host: &H) -> Option<(Preview, Option<Endpoint>, Option<Endpoint>)> {
    let (flow, state) = host.flow();
    let p = state.preview(flow).or_else(|| {
        let (wire, position) = host.pending_wire()?;
        let fixed = state.anchor(flow, wire.fixed)?;
        let loose = state.screen(position);
        let (start, end) = match wire.fixed.role {
            Role::Source => (fixed, loose),
            Role::Target => (loose, fixed),
        };
        Some(Preview {
            wire,
            start,
            end,
            candidate: None,
            valid: false,
        })
    })?;
    let home = p.wire.edge.and_then(|id| flow.edge(id)).map(|edge| {
        let c = edge.connection;
        if c.source == p.wire.fixed {
            c.target
        } else {
            c.source
        }
    });
    let candidate = p.candidate.filter(|&ep| Some(ep) != home);
    Some((p, candidate, home))
}

/// A clipped pane that fills its parent. The host owns Escape, Delete and deactivation.
pub fn flow_element<H: FlowHost>(
    host: &H,
    window: &mut Window,
    cx: &mut Context<H>,
) -> impl IntoElement + use<H> {
    let (flow, state) = host.flow();
    let zoom = state.zoom();
    let look = Look::new(cx);
    let view = cx.entity();
    let pane: Pane = Rc::new(Cell::new(Bounds::default()));
    // The wire under the pointer, kept across frames for its highlight and cursor.
    let key = ("gc-flow-hover", view.entity_id());
    let hover = window.use_keyed_state(key, cx, |_, _| None::<EdgeId>);
    let hovered = (*hover.read(cx)).filter(|_| !state.active());

    let mut root = div()
        .id(("gc-flow", view.entity_id()))
        .relative()
        .size_full()
        .overflow_hidden()
        .bg(look.pane)
        // Cards, sockets and the overview consume their presses, so this sees the bare pane:
        // the topmost wire first, then a double-click to add, then a pan or marquee.
        .on_mouse_down(
            MouseButton::Left,
            cx.listener({
                let pane = pane.clone();
                move |host: &mut H, e: &MouseDownEvent, window, cx| {
                    let bounds = pane.get();
                    let at = local(bounds.origin, e.position);
                    window.focus(host.focus_handle(), cx);
                    let shift = e.modifiers.shift;
                    let wire = if shift { None } else { pick(&*host, at) };
                    // The first click selected the wire; the second offers to split it here.
                    if let Some(edge) = wire
                        && e.click_count == 2
                    {
                        let (_, state) = host.flow_mut();
                        state.cancel();
                        let world = state.world(at);
                        cx.stop_propagation();
                        host.reroute(edge, world, window, cx);
                        cx.notify();
                        return;
                    }
                    let (flow, state) = host.flow_mut();
                    if wire.is_some() {
                        cx.stop_propagation();
                    }
                    if wire.is_none() && !shift && e.click_count == 2 {
                        state.cancel();
                        let request = EditRequest {
                            base: flow.revision(),
                            edit: Edit::InsertAt {
                                position: state.world(at),
                                wire: None,
                            },
                        };
                        cx.stop_propagation();
                        host.request(request, window, cx);
                    } else {
                        let press = match wire {
                            Some(id) => Press::Edge(id),
                            None if shift => Press::Marquee,
                            None => Press::Pane,
                        };
                        state.press(flow, press, at);
                    }
                    cx.notify();
                }
            }),
        )
        // Only presses no element consumed arrive here: the topmost wire, else the pane.
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(on_menu(&pane, |host: &H, at: Vec2| {
                pick(host, at).map_or(MenuTarget::Pane, MenuTarget::Edge)
            })),
        )
        .on_mouse_move(cx.listener({
            let (pane, hover) = (pane.clone(), hover.clone());
            move |host: &mut H, e: &MouseMoveEvent, _, cx| {
                let bounds = pane.get();
                let target = match e.pressed_button {
                    Some(_) => None,
                    None => hover_target(&*host, bounds, local(bounds.origin, e.position)),
                };
                hover.update(cx, |hovered, cx| {
                    if *hovered != target {
                        *hovered = target;
                        cx.notify();
                    }
                });
            }
        }))
        .on_hover({
            let hover = hover.clone();
            move |entered: &bool, _, cx: &mut App| {
                if !*entered {
                    hover.update(cx, |hovered, cx| {
                        if hovered.take().is_some() {
                            cx.notify();
                        }
                    });
                }
            }
        })
        .on_scroll(cx.listener({
            let pane = pane.clone();
            move |host: &mut H, e: &ScrollEvent, _, cx| {
                let (_, state) = host.flow_mut();
                if state.active() {
                    return;
                }
                let lines = match e.delta {
                    ScrollDelta::Lines(delta) => delta.y,
                    ScrollDelta::Pixels(delta) => f32::from(delta.y) / 48.,
                };
                let zoom = state.zoom() * (lines * 0.15).clamp(-1., 1.).exp();
                state.zoom_at(local(pane.get().origin, e.position), zoom);
                cx.stop_propagation();
                cx.notify();
            }
        }))
        .child(
            canvas(
                {
                    let pane = pane.clone();
                    move |bounds, _, _| pane.set(bounds)
                },
                {
                    let view = view.clone();
                    move |bounds, (), window, cx| paint(&view, bounds, look, hovered, window, cx)
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        );
    if hovered.is_some() {
        root = root.cursor_pointer();
    }

    // The pane lies inside the window, so this culls conservatively without last frame's size.
    let viewport = window.viewport_size();
    let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
    let live = live(host).filter(|(p, ..)| p.start != p.end);
    // Both ends of the selected wire can be picked up while no wire is being dragged.
    let ends = state
        .selected_edge()
        .filter(|_| live.is_none())
        .and_then(|id| flow.edge(id))
        .map(|edge| edge.connection);
    let detached = live.and_then(|(_, _, home)| home);
    // Legible at 50%: text and insets stop shrinking before the header does.
    let font = (13. * zoom).clamp(10., 22.);
    // A relay's socket targets reach `2 * SOCKET_HIT` outward from its sides.
    let visible = |at: Vec2, frame: Vec2| {
        let m = 2. * SOCKET_HIT;
        at.x - m <= width
            && at.y - m <= height
            && at.x + frame.x + m >= 0.
            && at.y + frame.y + m >= 0.
    };
    // Group frames are painted behind the wires; only their header band and grip are
    // elements, beneath every card and relay so a child never loses a press to its group.
    for node in groups(flow) {
        let at = state.screen(state.position(flow, node));
        let frame = state.size(flow, node) * zoom;
        if !visible(at, frame) {
            continue;
        }
        let (id, selected) = (node.id, state.selected(node.id));
        let band = group_header(at, frame, zoom);
        let grab = corner_grip(at, frame, zoom);
        let font = (12. * zoom).clamp(10., 20.);
        root = root
            .child(
                div()
                    .id(("gc-flow-group", id.0))
                    .absolute()
                    .left(px(at.x))
                    .top(px(at.y))
                    .w(px(frame.x))
                    .h(px(band.max.y - band.min.y))
                    .flex()
                    .items_center()
                    .px(px((12. * zoom).max(7.)))
                    .overflow_hidden()
                    .text_color(if selected {
                        look.accent
                    } else {
                        look.ink.opacity(0.72)
                    })
                    .cursor_grab()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(on_press(&pane, header_press::<H>(id))),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(on_menu(&pane, node_menu::<H>(id))),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(font))
                            .line_height(px(font * 1.25))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(SharedString::from(node.kind.clone())),
                    ),
            )
            .child(
                grip(&pane, id, selected, zoom, look, cx)
                    .absolute()
                    .left(px(grab.min.x))
                    .top(px(grab.min.y))
                    .size(px(grab.max.x - grab.min.x)),
            );
    }
    // Paint sockets with their owner so a later card covers both graphics and hitboxes.
    for node in flow.nodes() {
        let at = state.screen(state.position(flow, node));
        let frame = state.size(flow, node) * zoom;
        if node.shape == NodeShape::Group || !visible(at, frame) {
            continue;
        }
        let id = node.id;
        let selected = state.selected(id);
        let mark = status_mark(host.node_status(id), zoom, cx);
        let description = mark.as_ref().map(|(label, ..)| *label);
        let r = if node.shape == NodeShape::Reroute {
            RELAY_DOT
        } else {
            HANDLE_RADIUS
        };
        if node.shape == NodeShape::Reroute {
            // A pill in its type's colour: no header, body or grip. The whole pill between
            // its sockets moves and selects it.
            let grab = relay_grab(at, frame);
            let color = node
                .handles
                .first()
                .map_or(look.edge, |h| host.socket_color(h.socket, cx));
            let mut shadows = vec![
                BoxShadow::new(px(0.), px(1.), hsla(0., 0., 0., look.shade)).blur_radius(px(3.)),
            ];
            if selected {
                shadows.push(
                    BoxShadow::new(px(0.), px(0.), look.accent.opacity(0.35)).spread_radius(px(3.)),
                );
            }
            let pill = div()
                .absolute()
                .left(px(at.x - grab.min.x))
                .top(px(at.y - grab.min.y))
                .w(px(frame.x))
                .h(px(frame.y))
                .rounded_full()
                .border_color(if selected { look.accent } else { color })
                .bg(look.card.blend(color.opacity(0.28)))
                .shadow(shadows)
                .when_some(mark, |pill, (_, accent, icon)| {
                    pill.flex()
                        .items_center()
                        .justify_center()
                        .bg(look.card.blend(accent.opacity(0.12)))
                        .child(icon)
                });
            root = root.child(
                div()
                    .id(("gc-flow-node", id.0))
                    .when_some(description, |node, label| node.aria_description(label))
                    .occlude()
                    .absolute()
                    .left(px(grab.min.x))
                    .top(px(grab.min.y))
                    .w(px(grab.max.x - grab.min.x))
                    .h(px(grab.max.y - grab.min.y))
                    .cursor_grab()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(on_press(&pane, header_press::<H>(id))),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(on_menu(&pane, node_menu::<H>(id))),
                    )
                    .child(if selected {
                        pill.border_2()
                    } else {
                        pill.border_1()
                    }),
            );
        } else {
            // A folded card shows its kind and never builds the registered body.
            let folded = node.collapsed;
            let (title, body) = if folded {
                (SharedString::from(node.kind.clone()), None)
            } else {
                let content = host.registry().render(host, node, zoom, frame, window, cx);
                (content.title, Some(content.body))
            };
            let band = HEADER_HEIGHT * zoom;
            let tint = if selected { look.chosen } else { look.header };
            // The disclosure target stays usable at 50% and does not crowd the title at 200%.
            let knob = (22. * zoom).clamp(16., 40.).min(band);
            let verb = if folded { "Expand" } else { "Collapse" };
            let chevron = Button::new(("gc-flow-fold", id.0))
                .ghost()
                .with_size(px(knob))
                .icon(if folded {
                    IconName::ChevronRight
                } else {
                    IconName::ChevronDown
                })
                .accessibility_label(SharedString::from(format!("{verb} {title}")))
                .aria_expanded(!folded)
                .tooltip(verb)
                .flex_none()
                .cursor_pointer()
                .text_color(look.ink.opacity(0.72))
                // The chevron folds on click; its press must not select or drag the card.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(
                    cx.listener(move |host: &mut H, _: &ClickEvent, window, cx| {
                        toggle_fold(host, id, window, cx)
                    }),
                );
            let header = div()
                .flex_none()
                .h(px(band))
                .flex()
                .items_center()
                .gap(px((6. * zoom).max(4.)))
                // Target sockets on the left edge are painted above the card and reach
                // `SOCKET_HIT` inward; the chevron starts beyond them at every zoom.
                .pl(px((6. * zoom).max(SOCKET_HIT)))
                .child(chevron);
            let title = div()
                .min_w_0()
                .truncate()
                .text_size(px(font))
                .line_height(px(font * 1.25))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title);
            let header = if let Some((label, accent, icon)) = mark {
                let text = (11. * zoom).clamp(9., 18.);
                // Keep room for the title, disclosure and sockets before adding the word.
                header
                    .pr(px((12. * zoom).max(SOCKET_HIT)))
                    .child(div().flex_none().child(icon))
                    .child(title.flex_1())
                    .when(frame.x >= 14. * text, |header| {
                        header.child(
                            div()
                                .flex_none()
                                .rounded_full()
                                .bg(accent.opacity(0.15))
                                .px(px(0.6 * text))
                                .text_size(px(text))
                                .line_height(px(1.7 * text))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(label),
                        )
                    })
            } else {
                header
                    .pr(px((12. * zoom).max(7.)))
                    .child(
                        div()
                            .flex_none()
                            .size(px((8. * zoom).max(5.)))
                            .rounded_full()
                            .bg(look.accent),
                    )
                    .child(title)
            };
            let mut shadows = vec![
                BoxShadow::new(px(0.), px(zoom), hsla(0., 0., 0., look.shade))
                    .blur_radius(px(2. * zoom)),
                BoxShadow::new(px(0.), px(6. * zoom), hsla(0., 0., 0., look.shade))
                    .blur_radius(px(16. * zoom)),
            ];
            if selected {
                shadows.push(
                    BoxShadow::new(px(0.), px(0.), look.accent.opacity(0.3)).spread_radius(px(3.)),
                );
            }
            let card = div()
                .id(("gc-flow-node", id.0))
                .when_some(description, |node, label| node.aria_description(label))
                .occlude()
                .absolute()
                .left(px(at.x))
                .top(px(at.y))
                .w(px(frame.x))
                .h(px(frame.y))
                .flex()
                .flex_col()
                .overflow_hidden()
                .rounded(px(10. * zoom))
                .border_1()
                .border_color(if selected { look.accent } else { look.border })
                .text_color(look.ink)
                .shadow(shadows);
            root = root.child(match body {
                // The whole folded face selects, drags and offers the card's menu.
                None => card
                    .bg(tint)
                    .cursor_grab()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(on_press(&pane, header_press::<H>(id))),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(on_menu(&pane, node_menu::<H>(id))),
                    )
                    .child(header),
                Some(body) => {
                    let hit = (18. * zoom).clamp(12., 28.);
                    let grip = grip(&pane, id, selected, zoom, look, cx)
                        .absolute()
                        .right_0()
                        .bottom_0()
                        .size(px(hit));
                    card.bg(look.card)
                        // A child with its own menu consumes the secondary press first.
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(on_menu(&pane, node_menu::<H>(id))),
                        )
                        .child(
                            header
                                .rounded_t(px(10. * zoom - 1.))
                                .bg(tint)
                                .border_b_1()
                                .border_color(look.border)
                                .cursor_grab()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(on_press(&pane, header_press::<H>(id))),
                                ),
                        )
                        .child(
                            div()
                                .relative()
                                .flex_1()
                                .min_h_0()
                                .overflow_hidden()
                                .child(body),
                        )
                        .child(grip)
                }
            });
        }
        if host.has_breakpoint(id) {
            // Paint above the owner, outside its clipped layout, without a hit target.
            // Straddle the pill's top rim to leave the centre free for the run glyph.
            let radius = (6. * zoom).clamp(4., 10.);
            let center = if node.shape == NodeShape::Reroute {
                at + Vec2::new(frame.x * 0.25, 0.)
            } else {
                at + Vec2::new((12. * zoom).max(SOCKET_HIT), radius + 1.)
            };
            root = root.child(
                div()
                    .absolute()
                    .left(px(center.x - radius))
                    .top(px(center.y - radius))
                    .size(px(2. * radius))
                    .rounded_full()
                    .border_1()
                    .border_color(look.card)
                    .bg(look.danger),
            );
        }
        for handle in &node.handles {
            let ep = Endpoint {
                node: id,
                role: handle.role,
                key: handle.key,
            };
            let Some(c) = state.anchor(flow, ep) else {
                continue;
            };
            // Hollow when free, filled with the type colour when wired.
            let color = host.socket_color(handle.socket, cx);
            let mut inner = if flow.degree(ep) > usize::from(Some(ep) == detached) {
                color
            } else {
                look.card
            };
            let mut ring = color;
            let mut halo = None;
            let mut alpha = 1.;
            let mut cursor = CursorStyle::Crosshair;
            match live {
                Some((p, candidate, home)) => {
                    if candidate == Some(ep) && p.valid {
                        (inner, ring) = (color, look.accent);
                        halo = Some((look.accent.opacity(0.45), 4.));
                    } else if candidate == Some(ep) {
                        (inner, ring) = (look.card, look.danger);
                        halo = Some((look.danger.opacity(0.3), 3.));
                    } else if ep == p.wire.fixed {
                        inner = color;
                        halo = Some((color.opacity(0.35), 3.));
                    } else if Some(ep) == home {
                        // The end the wire left keeps its resting look.
                    } else if state.can_drop(flow, ep) {
                        halo = Some((color.opacity(0.3), 3.));
                    } else {
                        alpha = 0.28;
                    }
                }
                None if ends.is_some_and(|w| w.source == ep || w.target == ep) => {
                    (inner, ring) = (color, look.accent);
                    halo = Some((look.accent.opacity(0.4), 3.5));
                    cursor = CursorStyle::OpenHand;
                }
                None => {}
            }
            let mut dot = div()
                .size(px(2. * r))
                .rounded_full()
                .border_2()
                .border_color(ring)
                .bg(inner)
                .group_hover("gc-flow-socket", move |style| {
                    style.size(px(2. * r + 3.)).shadow(vec![
                        BoxShadow::new(px(0.), px(0.), color.opacity(0.35)).spread_radius(px(3.)),
                    ])
                });
            if let Some((tint, spread)) = halo {
                dot = dot.shadow(vec![
                    BoxShadow::new(px(0.), px(0.), tint).spread_radius(px(spread)),
                ]);
            }
            // The dot stays centred on its anchor even when the target is shifted outward.
            let hit = socket_hit(node.shape, handle.role, c);
            root = root.child(
                div()
                    .absolute()
                    .left(px(hit.min.x))
                    .top(px(hit.min.y))
                    .w(px(hit.max.x - hit.min.x))
                    .h(px(hit.max.y - hit.min.y))
                    .opacity(alpha)
                    .group("gc-flow-socket")
                    .cursor(cursor)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(on_press(&pane, move |_: &H, _, e: &MouseDownEvent| {
                            Some(if e.modifiers.control && e.modifiers.alt {
                                Press::Fresh(ep)
                            } else {
                                Press::Handle(ep)
                            })
                        })),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(on_menu(&pane, node_menu::<H>(id))),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(c.x - SOCKET_HIT - hit.min.x))
                            .top(px(c.y - SOCKET_HIT - hit.min.y))
                            .size(px(2. * SOCKET_HIT))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(dot),
                    ),
            );
        }
    }
    if let Some(Rect { min, max }) = state.marquee() {
        root = root.child(
            div()
                .absolute()
                .left(px(min.x))
                .top(px(min.y))
                .w(px(max.x - min.x))
                .h(px(max.y - min.y))
                .rounded(px(2.))
                .border_1()
                .border_color(look.accent.opacity(0.8))
                .bg(look.accent.opacity(0.08)),
        );
    }
    root.child(
        div()
            .absolute()
            .right(px(MAP_INSET))
            .bottom(px(MAP_INSET))
            .w(px(MAP.x))
            .h(px(MAP.y))
            .overflow_hidden()
            .rounded(px(8.))
            .border_1()
            .border_color(look.border)
            .bg(look.card.opacity(0.94))
            .shadow(vec![
                BoxShadow::new(px(0.), px(4.), hsla(0., 0., 0., look.shade)).blur_radius(px(12.)),
            ])
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(on_press(&pane, |host: &H, bounds, _: &MouseDownEvent| {
                    overview(host, bounds).map(Press::Minimap)
                })),
            )
            // The overview has no menu, and the pane beneath must not open one either.
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            // The overview owns its wheel too: it must not zoom the canvas under it.
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, cx| {
                        paint_overview(&view, pane.get(), bounds, look, window, cx)
                    },
                )
                .size_full(),
            ),
    )
}

/// Paint world-aligned grid, wires and the connection preview, then register root
/// listeners so a gesture follows the pointer anywhere and ends exactly once.
fn paint<H: FlowHost>(
    view: &Entity<H>,
    bounds: Bounds<Pixels>,
    look: Look,
    hovered: Option<EdgeId>,
    window: &mut Window,
    cx: &mut App,
) {
    let cx: &App = cx;
    let host = view.read(cx);
    let (flow, state) = host.flow();
    let zoom = state.zoom();
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        grid(state, bounds, look.dot, window);
        group_frames(flow, state, bounds, look, window);
        let width = (1.75 * zoom).clamp(1.25, 4.5);
        let live = live(host).filter(|(p, ..)| p.start != p.end);
        let committed = |window: &mut Window, id, path: &EdgePath, width, color| {
            if stroke(window, bounds, state, path, width, color, false)
                && let Some(progress) = host.wire_progress(id)
            {
                pulse(window, bounds, state, path, progress, color, look.pane);
            }
        };
        // The moving wire is drawn by its preview; the selected wire is drawn on top.
        let moving = live.and_then(|(p, ..)| p.wire.edge);
        let selected = state.selected_edge();
        let mut chosen = None;
        for edge in flow.edges() {
            if Some(edge.id) == moving {
                continue;
            }
            if Some(edge.id) == selected {
                chosen = Some(edge);
                continue;
            }
            let Some(path) = route(host, edge) else {
                continue;
            };
            let c = edge.connection;
            let lit = Some(edge.id) == hovered
                || state.selected(c.source.node)
                || state.selected(c.target.node);
            let alpha = match (live.is_some(), lit) {
                (true, _) => 0.4,
                (false, true) => 1.,
                (false, false) => 0.8,
            };
            let width = if lit { width + 1. } else { width };
            let color = wire_color(host, c, cx).opacity(alpha);
            committed(window, edge.id, &path, width, color);
        }
        if let Some(edge) = chosen
            && let Some(path) = route(host, edge)
        {
            // A glow, a pane-coloured casing to part it from crossing wires, then the wire.
            let color = wire_color(host, edge.connection, cx);
            let glow = look.accent.opacity(0.3);
            stroke(window, bounds, state, &path, width + 9., glow, false);
            stroke(window, bounds, state, &path, width + 4., look.pane, false);
            committed(window, edge.id, &path, width + 1.5, color);
        }
        if let Some((p, candidate, _)) = live {
            let color = flow
                .handle(p.wire.fixed)
                .map_or(look.accent, |h| host.socket_color(h.socket, cx));
            let (color, dashed) = match candidate {
                Some(_) if p.valid => (color, false),
                Some(_) => (look.danger, true),
                None => (color.opacity(0.9), true),
            };
            let path = host
                .router(None)
                .route(state.world(p.start), state.world(p.end));
            stroke(window, bounds, state, &path, width + 1., color, dashed);
            if candidate.is_none() {
                let loose = match p.wire.fixed.role {
                    Role::Source => p.end,
                    Role::Target => p.start,
                };
                let radius = 4.;
                let dot = Bounds::new(
                    bounds.origin + point(px(loose.x - radius), px(loose.y - radius)),
                    size(px(2. * radius), px(2. * radius)),
                );
                window.paint_quad(fill(dot, color).corner_radii(px(radius)));
            }
        }
    });

    let origin = bounds.origin;
    let host = view.downgrade();
    window.on_mouse_event({
        let host = host.clone();
        move |e: &MouseMoveEvent, phase, _, cx| {
            if phase != DispatchPhase::Capture {
                return;
            }
            host.update(cx, |host, cx| {
                let (flow, state) = host.flow_mut();
                if !state.active() {
                    return;
                }
                // A move without the button means the release was lost.
                if e.pressed_button == Some(MouseButton::Left) {
                    let at = local(origin, e.position);
                    state.drag_over(flow, at, over_minimap(extent(bounds), at));
                } else {
                    state.cancel();
                }
                cx.notify();
            })
            .ok();
        }
    });
    window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture || e.button != MouseButton::Left {
            return;
        }
        host.update(cx, |host, cx| {
            let (flow, state) = host.flow_mut();
            if !state.active() {
                return;
            }
            let at = local(origin, e.position);
            // A wire dropped through the overview neither connects nor asks for a node.
            let through_map = state.preview(flow).is_some() && over_minimap(extent(bounds), at);
            let request = if bounds.contains(&e.position) && !through_map {
                state.release(flow, at)
            } else {
                state.cancel();
                None
            };
            if let Some(request) = request {
                host.request(request, window, cx);
            }
            cx.notify();
        })
        .ok();
    });
}

/// Live node frames and the visible viewport, projected by the overview transform.
fn paint_overview<H: FlowHost>(
    view: &Entity<H>,
    pane: Bounds<Pixels>,
    bounds: Bounds<Pixels>,
    look: Look,
    window: &mut Window,
    cx: &mut App,
) {
    let host = view.read(cx);
    let Some(map) = overview(host, pane) else {
        return;
    };
    let (flow, state) = host.flow();
    let at = |world: Vec2| {
        let p = map.screen(world);
        pane.origin + point(px(p.x), px(p.y))
    };
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        let frame = |node: &Node<H::N>| {
            let min = state.position(flow, node);
            Bounds::from_corners(at(min), at(min + state.size(flow, node)))
        };
        // Groups as outlines beneath their contents, so children stay legible.
        for node in groups(flow) {
            let border = if state.selected(node.id) {
                look.accent.opacity(0.85)
            } else {
                look.ink.opacity(0.3)
            };
            window.paint_quad(quad(
                frame(node),
                px(2.),
                look.ink.opacity(0.05),
                px(1.),
                border,
                BorderStyle::default(),
            ));
        }
        for node in flow.nodes().iter().filter(|n| n.shape != NodeShape::Group) {
            let color = if state.selected(node.id) {
                look.accent.opacity(0.85)
            } else {
                look.ink.opacity(0.22)
            };
            window.paint_quad(fill(frame(node), color).corner_radii(px(2.)));
        }
        let visible =
            Bounds::from_corners(at(state.world(Vec2::ZERO)), at(state.world(extent(pane))));
        window.paint_quad(quad(
            visible,
            px(3.),
            look.accent.opacity(0.08),
            px(1.5),
            look.accent.opacity(0.9),
            BorderStyle::default(),
        ));
    });
}

/// Translucent group frames, outermost first, behind the wires: a tinted body, a header
/// band and a border, accented when selected. Their elements only carry the title and grip.
fn group_frames<N, E>(
    flow: &Flow<N, E>,
    state: &FlowState,
    bounds: Bounds<Pixels>,
    look: Look,
    window: &mut Window,
) {
    let zoom = state.zoom();
    let pane = extent(bounds);
    let radius = (10. * zoom).clamp(4., 14.);
    for node in groups(flow) {
        let at = state.screen(state.position(flow, node));
        let frame = state.size(flow, node) * zoom;
        if at.x > pane.x || at.y > pane.y || at.x + frame.x < 0. || at.y + frame.y < 0. {
            continue;
        }
        let selected = state.selected(node.id);
        let rect = Bounds::new(
            bounds.origin + point(px(at.x), px(at.y)),
            size(px(frame.x), px(frame.y)),
        );
        window.paint_quad(fill(rect, look.group).corner_radii(px(radius)));
        let band = group_header(at, frame, zoom);
        let band = Bounds::new(
            rect.origin,
            size(rect.size.width, px(band.max.y - band.min.y)),
        );
        let top = Corners {
            top_left: px(radius),
            top_right: px(radius),
            bottom_right: px(0.),
            bottom_left: px(0.),
        };
        let tint = if selected {
            look.group_chosen
        } else {
            look.group_header
        };
        window.paint_quad(fill(band, tint).corner_radii(top));
        window.paint_quad(quad(
            rect,
            px(radius),
            hsla(0., 0., 0., 0.),
            px(if selected { 1.5 } else { 1. }),
            if selected {
                look.accent
            } else {
                look.group_border
            },
            BorderStyle::default(),
        ));
    }
}

fn grid(state: &FlowState, bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    let mut step = GRID * state.zoom();
    while step < MIN_GAP {
        step *= 2.;
    }
    let shift = state.screen(Vec2::ZERO);
    let radius = if state.zoom() < 1. { 0.6 } else { 0.8 };
    let (ox, oy) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let scale = window.scale_factor();
    let snap = |v: f32| (v * scale).round() / scale;
    let mut y = shift.y.rem_euclid(step);
    while y < height {
        let mut x = shift.x.rem_euclid(step);
        while x < width {
            let dot = Bounds::new(
                point(px(snap(ox + x - radius)), px(snap(oy + y - radius))),
                size(px(2. * radius), px(2. * radius)),
            );
            window.paint_quad(fill(dot, color).corner_radii(px(radius)));
            x += step;
        }
        y += step;
    }
}

/// Project and stroke a world path, returning whether it was painted. Cull by the router's
/// conservative world bounds, never by the visibility of the endpoints.
fn stroke(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    state: &FlowState,
    path: &EdgePath,
    width: f32,
    color: Hsla,
    dashed: bool,
) -> bool {
    let (size, m) = (extent(bounds), width + 2.);
    let (lo, hi) = (state.screen(path.bounds.min), state.screen(path.bounds.max));
    if hi.x < -m || hi.y < -m || lo.x > size.x + m || lo.y > size.y + m {
        return false;
    }
    let at = |world: Vec2| {
        let p = state.screen(world);
        bounds.origin + point(px(p.x), px(p.y))
    };
    let mut builder = PathBuilder::stroke(px(width));
    if dashed {
        builder = builder.dash_array(&[px(6.), px(4.)]);
    }
    builder.move_to(at(path.start));
    for segment in &path.segments {
        match *segment {
            Segment::Line(to) => builder.line_to(at(to)),
            Segment::Quadratic(control, to) => builder.curve_to(at(to), at(control)),
            Segment::Cubic(a, b, to) => builder.cubic_bezier_to(at(to), at(a), at(b)),
        }
    }
    let Ok(path) = builder.build() else {
        return false;
    };
    window.paint_path(path, color);
    true
}

/// A transfer follows the same world path as the wire, but keeps a constant size in
/// logical pixels. It paints beneath the sockets and has no hit target of its own.
fn pulse(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    state: &FlowState,
    path: &EdgePath,
    progress: f32,
    color: Hsla,
    pane: Hsla,
) {
    let world = path.point_at(progress);
    let local = state.screen(world);
    let center = bounds.origin + point(px(local.x), px(local.y));
    if !bounds.contains(&center) {
        return;
    }
    // Sample just ahead for the direction, or behind at the very end of the wire.
    let step = if progress <= 0.995 { 0.005 } else { -0.005 };
    let delta = path.point_at(progress + step) - world;
    let length = delta.length();
    if length == 0. {
        return;
    }
    let forward = delta * (step.signum() / length);
    let side = Vec2::new(-forward.y, forward.x);
    let disk = |radius: f32| {
        Bounds::new(
            center - point(px(radius), px(radius)),
            size(px(2. * radius), px(2. * radius)),
        )
    };
    window.paint_quad(fill(disk(11.), color.opacity(0.25)).corner_radii(px(11.)));
    window.paint_quad(quad(
        disk(7.5),
        px(7.5),
        pane,
        px(1.25),
        color,
        BorderStyle::default(),
    ));
    let at = |d: Vec2| center + point(px(d.x), px(d.y));
    let mut arrow = PathBuilder::fill();
    arrow.move_to(at(forward * 5.));
    arrow.line_to(at(side * 4. - forward * 3.));
    arrow.line_to(at(side * -4. - forward * 3.));
    arrow.close();
    if let Ok(path) = arrow.build() {
        window.paint_path(path, color);
    }
}
