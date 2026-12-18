//! Native GPUI Kit surface for a [`Flow`]: registered node bodies in projected cards, group
//! frames, typed relay pills, selection, resize grips, typed sockets, routed and pickable
//! wires, a selection rectangle, an overview map and a grid, clipped to a pane that fills
//! its parent. Group frames paint behind wires; only their header band and grip take presses.
//! A card folds to its title row with a disclosure chevron; a folded card builds no body or
//! grip and its whole face drags. A compact group instead keeps its projected port rows
//! and opens without unfolding. A secondary press reports the frontmost owner to the host.
//!
//! Every frame registers fresh listeners. They read the host's state and the pane bounds
//! captured in this frame's prepaint at event time, so no listener keeps a stale document,
//! viewport or pane. Only the last pane-local hover point survives between frames.

use std::{borrow::Cow, cell::Cell, rc::Rc};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, tooltip::Tooltip};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, BorderStyle, Bounds, BoxShadow, ClickEvent, ContentMask, Corners, CursorStyle,
    DispatchPhase, Div, Entity, FocusHandle, FontWeight, Hsla, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, Point, ScrollDelta, ScrollEvent,
    SharedString, Window, canvas, div, fill, hsla, point, px, quad, size,
};

use crate::{
    Connection, Edge, EdgeId, EdgePath, EdgeRouter, Edit, EditRequest, Endpoint, Flow,
    FlowAppearance, FlowState, HANDLE_RADIUS, HEADER_HEIGHT, MenuTarget, MiniMap, Node, NodeId,
    NodeRegistry, NodeShape, NodeStatus, Press, Preview, Rect, Role, Scene, Segment, Socket, Vec2,
    scene::overview_bins,
};

/// Grid pitch in world units, doubled until dots are at least `MIN_GAP` logical px apart.
const GRID: f32 = 24.;
const MIN_GAP: f32 = 18.;
/// Overview size and its inset from the pane's lower right corner, in logical px.
type MapLayout = (Vec2, Vec2);
const DEFAULT_MAP: MapLayout = (Vec2::new(184., 124.), Vec2::new(12., 12.));
/// Wire picking distance in logical px, independent of zoom.
const PICK: f32 = 7.;
/// Half the square that accepts a socket press, independent of the painted radius.
const SOCKET_HIT: f32 = 10.;
/// A relay's socket targets reach this far into its pill, in logical px; the rest of the
/// pill is its grab area, at least `RELAY_GRAB` logical px tall at any zoom.
const RELAY_INSET: f32 = 3.;
const RELAY_GRAB: f32 = 20.;
/// A relay's socket dot radius in logical px, smaller than a card's so the pill stays visible.
const RELAY_DOT: f32 = 4.5;
/// A grip can extend past a very small frame. Relay hit targets extend up to two
/// socket radii beyond the pill; both must survive a point query and pane clipping.
const MAX_GRIP: f32 = 28.;
const NODE_MARGIN: f32 = MAX_GRIP.max(2. * SOCKET_HIT);
/// Extra width of the selected wire's outermost stroke.
const GLOW: f32 = 9.;
/// Custom surfaces trade detail for readable labels, then for silhouettes. This only
/// scales the paint; the projected shells, socket targets and picking tolerance stay put.
const COMPACT: f32 = 0.65;
const OVERVIEW: f32 = 0.42;
const SILHOUETTE: f32 = 0.23;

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
    /// Override the theme-driven surface, including its grid and overview layout.
    fn appearance(&self, _: &Window) -> Option<FlowAppearance> {
        None
    }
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
    /// A compact group is a projected card, not an editable leaf card.
    fn composite(&self, _: NodeId) -> bool {
        false
    }
    /// Whether this host supports opening an expanded or compact group.
    fn can_enter(&self, _: NodeId) -> bool {
        false
    }
    fn enter_group(&mut self, _: NodeId, _: &mut Window, _: &mut Context<Self>) {}
    /// Caption of a proxy socket, including its original owner and port.
    fn port_label(&self, _: Endpoint) -> Option<SharedString> {
        None
    }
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
    style: FlowAppearance,
    custom: bool,
    chosen: Hsla,
    edge: Hsla,
    danger: Hsla,
    group: Hsla,
    group_header: Hsla,
    group_chosen: Hsla,
    group_border: Hsla,
    shade: f32,
}

impl Look {
    fn new(cx: &App, appearance: Option<FlowAppearance>) -> Self {
        let theme = cx.theme();
        let dark = theme.is_dark();
        let custom = appearance.is_some();
        let style = appearance.unwrap_or_else(|| FlowAppearance {
            pane: theme.background.blend(theme.muted.opacity(0.45)),
            card: theme.background,
            header: theme.background.blend(theme.muted.opacity(0.6)),
            border: theme.border,
            ink: theme.foreground,
            accent: theme.primary,
            grid: theme
                .muted_foreground
                .opacity(if dark { 0.22 } else { 0.3 }),
            grid_pitch: Some(GRID),
            wire_width: 1.75,
            socket_radius: HANDLE_RADIUS,
            wire_midpoints: false,
            title_dot: true,
            minimap: Some(DEFAULT_MAP),
            map_ink: theme.foreground.opacity(0.22),
        });
        let tint = |light: f32, deep: f32| style.accent.opacity(if dark { deep } else { light });
        Self {
            style,
            custom,
            chosen: style.header.blend(tint(0.1, 0.2)),
            edge: if custom {
                style.ink
            } else {
                theme.muted_foreground.opacity(0.7)
            },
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

/// Shared by this frame's listeners. The current bounds are written in prepaint.
#[derive(Default)]
struct PaneState {
    bounds: Cell<Bounds<Pixels>>,
    hover_pending: Cell<bool>,
}
type Pane = Rc<PaneState>;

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

/// Convert a pane-local rectangle (or point) and logical pixel slop to world bounds.
fn query(state: &FlowState, min: Vec2, max: Vec2, margin: f32) -> Rect {
    let radius = margin / state.zoom();
    let pad = Vec2::new(radius, radius);
    Rect {
        min: state.world(min) - pad,
        max: state.world(max) + pad,
    }
}

fn world_frame<N, E>(flow: &Flow<N, E>, state: &FlowState, node: &Node<N>) -> Rect {
    let min = state.position(flow, node);
    Rect {
        min,
        max: min + state.size(flow, node),
    }
}

/// The index already tests frame intersection. A live drag or an unindexed host needs
/// the same cull against its current, possibly uncommitted geometry.
fn project<N, E>(
    flow: &Flow<N, E>,
    state: &FlowState,
    node: &Node<N>,
    area: Rect,
    indexed: bool,
) -> Option<(Vec2, Vec2)> {
    let min = state.position(flow, node);
    let size = state.size(flow, node);
    (indexed
        || area.intersects(Rect {
            min,
            max: min + size,
        }))
    .then(|| (state.screen(min), size * state.zoom()))
}

/// A missing index means all nodes, not an empty query result.
fn nodes<'a, N, E>(
    flow: &'a Flow<N, E>,
    indices: Option<&'a [usize]>,
) -> impl Iterator<Item = &'a Node<N>> {
    let nodes = flow.nodes();
    let count = indices.map_or(nodes.len(), <[usize]>::len);
    (0..count).map(move |slot| &nodes[indices.map_or(slot, |order| order[slot])])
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
    let hit = (18. * zoom).clamp(12., MAX_GRIP);
    Rect {
        min: max - Vec2::new(hit, hit),
        max,
    }
}

/// A relay's grab area: its pill between the socket targets, vertically centred and at
/// least `RELAY_GRAB` logical px tall.
fn relay_grab(at: Vec2, frame: Vec2) -> Rect {
    let (mid, half) = (at.y + frame.y * 0.5, frame.y.max(RELAY_GRAB) * 0.5);
    let inset = RELAY_INSET.min(frame.x * 0.5);
    Rect {
        min: Vec2::new(at.x + inset, mid - half),
        max: Vec2::new(at.x + frame.x - inset, mid + half),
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

/// Keep the document's parent-first stacking order even when a child precedes its
/// parent in the node list. Only the small, exact overview wants all indexed groups.
fn groups<'a, N, E>(
    flow: &'a Flow<N, E>,
    scene: Option<&'a Scene>,
    visible: Option<&[usize]>,
) -> impl Iterator<Item = &'a Node<N>> {
    let indexed = scene.map(|scene| {
        let mut order = Cow::Borrowed(scene.groups());
        if !order.is_empty()
            && let Some(visible) = visible
        {
            let mut ids: Vec<_> = visible
                .iter()
                .copied()
                .filter(|&i| flow.nodes()[i].shape == NodeShape::Group)
                .collect();
            ids.sort_unstable_by_key(|&i| scene.group_rank(i));
            order = Cow::Owned(ids);
        }
        (0..order.len()).map(move |i| &flow.nodes()[order[i]])
    });
    let live = scene.is_none().then(|| {
        flow.parents_first()
            .iter()
            .filter_map(|&id| flow.node(id))
            .filter(|node| node.shape == NodeShape::Group)
    });
    indexed
        .into_iter()
        .flatten()
        .chain(live.into_iter().flatten())
}

/// The lower-right resize grip for a card or group, positioned by the caller.
fn grip<H: FlowHost>(
    pane: &Pane,
    id: NodeId,
    selected: bool,
    zoom: f32,
    look: &Look,
    cx: &mut Context<H>,
) -> Div {
    let accent = look.style.accent;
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
        .when(selected || !look.custom, |grip| {
            let inset = (5. * zoom).clamp(3., 8.);
            grip.child(
                div()
                    .absolute()
                    .right(px(inset))
                    .bottom(px(inset))
                    .size(px((8. * zoom).clamp(6., 12.)))
                    .border_r_2()
                    .border_b_2()
                    .border_color(if selected {
                        accent.opacity(0.75)
                    } else {
                        look.edge.opacity(0.55)
                    })
                    .group_hover("gc-flow-grip", move |style| style.border_color(accent)),
            )
        })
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
        let at = local(pane.bounds.get().origin, e.position);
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

/// A compact group is drawn as a full-height card with `collapsed` clear, so its
/// disclosure always expands the group rather than folding the projected card.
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
            collapsed: !node.collapsed && !host.composite(id),
        },
    };
    host.request(request, window, cx);
    cx.notify();
}

fn open_group<H: FlowHost>(host: &mut H, id: NodeId, window: &mut Window, cx: &mut Context<H>) {
    window.focus(host.focus_handle(), cx);
    host.flow_mut().1.cancel();
    host.enter_group(id, window, cx);
    cx.notify();
}

/// The trailing action in a group header. A small expanded frame can still be
/// folded with the same disclosure glyph used by ordinary cards.
fn group_action<H: FlowHost>(
    id: NodeId,
    compact: bool,
    width: f32,
    zoom: f32,
    cx: &mut Context<H>,
) -> Button {
    let (label, tip) = if compact {
        ("Open", "Open subflow without expanding it")
    } else {
        ("Compact", "Show as a single subflow card")
    };
    let button = Button::new(("gc-flow-group-action", id.0))
        .accessibility_label(format!("{label} subflow #{}", id.0))
        .tooltip(tip)
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(
            cx.listener(move |host: &mut H, _: &ClickEvent, window, cx| {
                if !host.can_enter(id) {
                    return;
                }
                if compact {
                    open_group(host, id, window, cx);
                } else {
                    toggle_fold(host, id, window, cx);
                }
            }),
        );
    let text = (12. * zoom).clamp(10., 20.);
    if !compact && width < 12. * text {
        return button
            .ghost()
            .with_size(px((22. * zoom).clamp(16., 40.)))
            .icon(IconName::ChevronDown)
            .aria_expanded(true);
    }
    button
        .outline()
        .w(px(text * if compact { 3.6 } else { 5.8 }))
        .h(px((24. * zoom).clamp(16., 40.)))
        .px_0()
        .child(
            div()
                .text_size(px(text))
                .line_height(px(text * 1.25))
                .font_weight(FontWeight::SEMIBOLD)
                .child(label),
        )
}

/// Projected cards never use folded-card offsets. Centre each label on its own
/// handle, not on a row inferred from the order or number of opposite-side ports.
fn port_labels<H: FlowHost>(host: &H, node: &Node<H::N>, frame: Vec2, zoom: f32) -> Div {
    let text = (12. * zoom).clamp(10., 20.);
    let line = 1.4 * text;
    let inset = (16. * zoom).max(SOCKET_HIT + 2.);
    let width = (frame.x * 0.5 - inset - 5. * zoom).max(0.);
    // Absolute children start inside the card's one-pixel border.
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .children(node.handles.iter().filter_map(|handle| {
            let label = host.port_label(Endpoint {
                node: node.id,
                role: handle.role,
                key: handle.key,
            })?;
            let (side, left) = match handle.role {
                Role::Target => ("input", inset),
                Role::Source => ("output", frame.x - inset - width),
            };
            Some(
                div()
                    .id((side, handle.key))
                    .absolute()
                    .left(px(left - 1.))
                    .top(px(handle.offset * frame.y - 1. - line * 0.5))
                    .w(px(width))
                    .h(px(line))
                    .text_size(px(text))
                    .line_height(px(line))
                    .when(handle.role == Role::Source, |row| row.text_right())
                    .truncate()
                    .child(label.clone())
                    .tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx)),
            )
        }))
}

/// The overview's pane-local frame for a pane of `size`.
fn map_frame(size: Vec2, layout: Option<MapLayout>) -> Option<Rect> {
    let (map, inset) = layout?;
    let max = size - inset;
    Some(Rect {
        min: max - map,
        max,
    })
}

/// The pane clips the fixed-size frame at its top and left on small windows.
fn over_map(frame: Option<Rect>, local: Vec2) -> bool {
    local.x >= 0. && local.y >= 0. && frame.is_some_and(|rect| inside(rect, local))
}

/// Whether a pane-local point is covered by the default, theme-driven overview.
pub fn over_minimap(pane_size: Vec2, local: Vec2) -> bool {
    over_map(map_frame(pane_size, Some(DEFAULT_MAP)), local)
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
        let bounds = pane.bounds.get();
        let press = owner(&*host, bounds, e);
        // Shift is already Press::Toggle. Sockets, grips and buttons own their
        // presses independently, including the second click of a double-click.
        if let Some(Press::Header(id)) = press
            && e.click_count == 2
            && host.can_enter(id)
        {
            cx.stop_propagation();
            open_group(host, id, window, cx);
            return;
        }
        window.focus(host.focus_handle(), cx);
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
fn overview<H: FlowHost>(
    host: &H,
    pane: Bounds<Pixels>,
    layout: Option<MapLayout>,
) -> Option<(MiniMap, Rect)> {
    let (flow, state) = host.flow();
    let size = extent(pane);
    let frame = map_frame(size, layout)?;
    let viewport = query(state, Vec2::ZERO, size, 0.);
    let world = host
        .scene()
        .map_or_else(|| state.bounds(flow), Scene::bounds)
        .unwrap_or(viewport);
    let map = state
        .minimap_drag()
        .or_else(|| MiniMap::new(world, viewport, frame, size))?;
    Some((map, world))
}

/// The live world route of a committed edge.
fn route<H: FlowHost>(host: &H, edge: &Edge<H::E>) -> Option<EdgePath> {
    let (flow, state) = host.flow();
    let c = edge.connection;
    let a = state.world_anchor(flow, c.source)?;
    let b = state.world_anchor(flow, c.target)?;
    Some(host.router(Some(edge)).route(a, b))
}

/// Paint order, reversed for picking. The moving edge has only its preview; the selected
/// edge goes last. Query path bounds directly, independent of which cards are visible.
fn wires<H: FlowHost>(
    host: &H,
    area: Rect,
    moving: Option<EdgeId>,
) -> impl DoubleEndedIterator<Item = (&Edge<H::E>, Cow<'_, EdgePath>)> {
    let (flow, state) = host.flow();
    let edges = flow.edges();
    let selected = state.selected_edge().filter(|&id| Some(id) != moving);
    let indexed = host.scene().map(|scene| {
        let mut indices = scene.edges(area);
        if let Some(id) = selected
            && let Some(slot) = indices.iter().position(|&i| edges[i].id == id)
        {
            indices[slot..].rotate_left(1);
        }
        indices.into_iter().filter_map(move |i| {
            let edge = &edges[i];
            (Some(edge.id) != moving).then(|| (edge, Cow::Borrowed(scene.path(i))))
        })
    });
    let live = indexed.is_none().then(|| {
        edges
            .iter()
            .filter(move |edge| Some(edge.id) != selected)
            .chain(selected.and_then(|id| flow.edge(id)))
            .filter(move |edge| Some(edge.id) != moving)
            .filter_map(move |edge| route(host, edge).map(|path| (edge, Cow::Owned(path))))
    });
    indexed
        .into_iter()
        .flatten()
        .chain(live.into_iter().flatten())
}

/// Pick the topmost centerline within `PICK` logical px of a pane-local point.
fn pick<H: FlowHost>(host: &H, at: Vec2) -> Option<EdgeId> {
    let (_, state) = host.flow();
    let world = state.world(at);
    let tolerance = PICK / state.zoom();
    let moving = live(host).and_then(|(p, ..)| p.wire.edge);
    wires(host, query(state, at, at, PICK), moving)
        .rev()
        .find_map(|(edge, path)| path.hit_test(world, tolerance).then_some(edge.id))
}

/// The wire a press on the bare pane would select, or `None` while the pointer is over a
/// card, relay, group header or grip, or socket. A group's interior does not occlude
/// wires. The caller excludes points covered by the overview.
fn hover_target<H: FlowHost>(host: &H, p: Vec2) -> Option<EdgeId> {
    let (flow, state) = host.flow();
    if state.active() {
        return None;
    }
    let zoom = state.zoom();
    let area = query(state, p, p, NODE_MARGIN);
    let indices = host.scene().map(|scene| scene.nodes(area));
    for node in nodes(flow, indices.as_deref()) {
        let Some((at, frame)) = project(flow, state, node, area, indices.is_some()) else {
            continue;
        };
        if occludes(node.shape, at, frame, zoom, p) {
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
type Live = (Preview, Option<Endpoint>, Option<Endpoint>);

fn live<H: FlowHost>(host: &H) -> Option<Live> {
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
    if p.start == p.end {
        return None;
    }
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
    let look = Look::new(cx, host.appearance(window));
    let style = &look.style;
    let minimap = style.minimap;
    let view = cx.entity();
    let pane = Pane::default();
    let live = live(host);
    let idle = look.custom
        && live.is_none()
        && !state.active()
        && window.is_window_active()
        && window.is_window_hovered();
    // A stationary pointer can change targets after a route, document or view change.
    // Retain its position, never a wire ID that might belong to the previous scene.
    let key = ("gc-flow-hover", view.entity_id());
    let hover = window.use_keyed_state(key, cx, |_, _| None::<Vec2>);
    let hovered = (*hover.read(cx))
        .filter(|_| !look.custom || (idle && !window.last_input_was_keyboard()))
        .and_then(|at| hover_target(host, at));

    let mut root = div()
        .id(("gc-flow", view.entity_id()))
        .relative()
        .size_full()
        .overflow_hidden()
        .bg(style.pane)
        // Cards, sockets and the overview consume their presses, so this sees the bare pane:
        // the topmost wire first, then a double-click to add, then a pan or marquee.
        .on_mouse_down(
            MouseButton::Left,
            cx.listener({
                let pane = pane.clone();
                move |host: &mut H, e: &MouseDownEvent, window, cx| {
                    let bounds = pane.bounds.get();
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
            move |host: &mut H, e: &MouseMoveEvent, window, cx| {
                let bounds = pane.bounds.get();
                let at = local(bounds.origin, e.position);
                let pointer = (e.pressed_button.is_none()
                    && (!look.custom || idle)
                    && !over_map(map_frame(extent(bounds), minimap), at))
                .then_some(at);
                if look.custom && pointer.is_some() {
                    // A burst of moves needs one routed hit test, not one per pixel.
                    // Store the latest point, and repaint only on an edge transition.
                    hover.update(cx, |last, _| *last = pointer);
                    if !pane.hover_pending.replace(true) {
                        let (pane, hover) = (pane.clone(), hover.clone());
                        cx.on_next_frame(window, move |host, _, cx| {
                            pane.hover_pending.set(false);
                            let target = (*hover.read(cx)).and_then(|p| hover_target(host, p));
                            if target != hovered {
                                cx.notify();
                            }
                        });
                    }
                    return;
                }
                let target = pointer.and_then(|p| hover_target(&*host, p));
                hover.update(cx, |last, cx| {
                    *last = pointer;
                    if target != hovered {
                        cx.notify();
                    }
                });
            }
        }))
        .on_hover({
            let hover = hover.clone();
            move |entered: &bool, _, cx: &mut App| {
                if !*entered {
                    hover.update(cx, |last, cx| {
                        *last = None;
                        if hovered.is_some() {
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
                state.zoom_at(local(pane.bounds.get().origin, e.position), zoom);
                cx.stop_propagation();
                cx.notify();
            }
        }))
        .child(
            canvas(
                {
                    let pane = pane.clone();
                    move |bounds, _, _| pane.bounds.set(bounds)
                },
                {
                    let view = view.clone();
                    move |bounds, (), window, cx| {
                        paint(&view, bounds, &look, hovered, live, window, cx)
                    }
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
    let size = Vec2::new(f32::from(viewport.width), f32::from(viewport.height));
    // Include the lower card shadow (offset + blur) as well as the socket/grip targets.
    let area = query(state, Vec2::ZERO, size, NODE_MARGIN.max(22. * zoom));
    let scene = host.scene();
    let indices = scene.map(|scene| scene.nodes(area));
    // Both ends of the selected wire can be picked up while no wire is being dragged.
    let ends = state
        .selected_edge()
        .filter(|_| live.is_none())
        .and_then(|id| flow.edge(id))
        .map(|edge| edge.connection);
    let detached = live.and_then(|(_, _, home)| home);
    let compact = look.custom && zoom < COMPACT;
    let overview_scale = look.custom && zoom < OVERVIEW;
    let silhouette = look.custom && zoom < SILHOUETTE;
    let socket_scale = if compact { zoom / COMPACT } else { 1. };
    // Legible at 50%: text and insets stop shrinking before the header does.
    let (font, weight) = if compact {
        (
            (HEADER_HEIGHT * zoom - 1.).clamp(9., 10.),
            FontWeight::MEDIUM,
        )
    } else if style.title_dot {
        ((13. * zoom).clamp(10., 22.), FontWeight::SEMIBOLD)
    } else {
        (15. * zoom, FontWeight::NORMAL)
    };
    let header_radius = px((10. * zoom - 1.).max(0.));
    // Group frames are painted behind the wires; only their header band and grip are
    // elements, beneath every card and relay so a child never loses a press to its group.
    for node in groups(flow, scene, indices.as_deref()) {
        let Some((at, frame)) = project(flow, state, node, area, scene.is_some()) else {
            continue;
        };
        let (id, selected) = (node.id, state.selected(node.id));
        let band = group_header(at, frame, zoom);
        let grab = corner_grip(at, frame, zoom);
        let font = (12. * zoom).clamp(10., 20.);
        let enterable = host.can_enter(id);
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
                        style.accent
                    } else {
                        style.ink.opacity(0.72)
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
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(font))
                            .line_height(px(font * 1.25))
                            .font_weight(FontWeight::SEMIBOLD)
                            .when(!silhouette, |title| {
                                title.child(SharedString::from(node.kind.clone()))
                            }),
                    )
                    .when(enterable, |header| {
                        header
                            .gap(px(6. * zoom))
                            .child(group_action(id, false, frame.x, zoom, cx))
                    }),
            )
            .child(
                grip(&pane, id, selected, zoom, &look, cx)
                    .absolute()
                    .left(px(grab.min.x))
                    .top(px(grab.min.y))
                    .size(px(grab.max.x - grab.min.x)),
            );
    }
    // Paint sockets with their owner so a later card covers both graphics and hitboxes.
    for node in nodes(flow, indices.as_deref()) {
        if node.shape == NodeShape::Group {
            continue;
        }
        let Some((at, frame)) = project(flow, state, node, area, scene.is_some()) else {
            continue;
        };
        let id = node.id;
        let selected = state.selected(id);
        let mark = status_mark(host.node_status(id), zoom, cx);
        let description = mark.as_ref().map(|(label, ..)| *label);
        let r = if node.shape == NodeShape::Reroute {
            RELAY_DOT.min(style.socket_radius)
        } else {
            style.socket_radius
        } * socket_scale;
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
                    BoxShadow::new(px(0.), px(0.), style.accent.opacity(0.35))
                        .spread_radius(px(3.)),
                );
            }
            let pill = div()
                .absolute()
                .left(px(at.x - grab.min.x))
                .top(px(at.y - grab.min.y))
                .w(px(frame.x))
                .h(px(frame.y))
                .rounded_full()
                .border_color(if selected { style.accent } else { color })
                .bg(style.card.blend(color.opacity(0.28)))
                .shadow(shadows)
                .when_some(mark, |pill, (_, accent, icon)| {
                    pill.flex()
                        .items_center()
                        .justify_center()
                        .bg(style.card.blend(accent.opacity(if overview_scale {
                            0.55
                        } else {
                            0.12
                        })))
                        .when(!overview_scale, |pill| pill.child(icon))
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
            // A group has no registered editor, even if its kind matches a leaf kind.
            let composite = host.composite(id);
            let folded = node.collapsed || composite;
            let (title, body) = if composite {
                (SharedString::from(format!("Subflow #{}", id.0)), None)
            } else if folded {
                (SharedString::from(node.kind.clone()), None)
            } else {
                let content = host.registry().render(host, node, zoom, frame, window, cx);
                (content.title, Some(content.body))
            };
            let band = HEADER_HEIGHT * zoom;
            let tint = if selected { look.chosen } else { style.header };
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
                .text_color(style.ink.opacity(0.72))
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
                .when(!composite, |header| {
                    // Folded sockets can share the title row. Leave their targets clear.
                    if style.title_dot {
                        header
                            .gap(px((6. * zoom).max(4.)))
                            .pl(px((6. * zoom).max(SOCKET_HIT)))
                    } else {
                        let inset = if folded {
                            (9. * zoom).max(SOCKET_HIT)
                        } else {
                            9. * zoom
                        };
                        header.gap(px(5. * zoom)).pl(px(inset))
                    }
                })
                .child(chevron);
            let title = div()
                .min_w_0()
                .truncate()
                .when(overview_scale, |row| row.text_ellipsis_middle())
                .text_size(px(font))
                .line_height(px(if compact {
                    (font * 1.25).min(band - 1.)
                } else {
                    font * 1.25
                }))
                .font_weight(weight)
                .when(!silhouette, |row| row.child(title));
            let header = if composite {
                let tint = if selected {
                    look.group_chosen
                } else {
                    look.group_header
                };
                header
                    .rounded_t(header_radius)
                    .bg(style.card.blend(tint))
                    .border_b_1()
                    .border_color(look.group_border)
                    .px(px(8. * zoom))
                    .gap(px(4. * zoom))
                    .when_some(mark, |header, (_, _, icon)| {
                        header.child(div().flex_none().child(icon))
                    })
                    .child(title.flex_1())
                    .when(host.can_enter(id), |header| {
                        header.child(group_action(id, true, frame.x, zoom, cx))
                    })
            } else if let Some((label, accent, icon)) = mark {
                let text = (11. * zoom).clamp(9., 18.);
                // At overview scale a type-sized status dot leaves room for the title.
                let status = div()
                    .flex_none()
                    .when(overview_scale, |dot| {
                        dot.rounded_full().size(px((16. * zoom).max(3.))).bg(accent)
                    })
                    .when(!overview_scale, |mark| mark.child(icon));
                header
                    .pr(px(if overview_scale && !folded {
                        9. * zoom
                    } else {
                        (12. * zoom).max(SOCKET_HIT)
                    }))
                    .child(status)
                    .child(title.flex_1())
                    .when(!compact && frame.x >= 14. * text, |header| {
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
                    .pr(px(if style.title_dot {
                        (12. * zoom).max(7.)
                    } else {
                        9. * zoom
                    }))
                    .when(style.title_dot, |header| {
                        header.child(
                            div()
                                .flex_none()
                                .size(px((8. * zoom).max(5.)))
                                .rounded_full()
                                .bg(style.accent),
                        )
                    })
                    .child(title)
            };
            let mut shadows = vec![
                BoxShadow::new(px(0.), px(zoom), hsla(0., 0., 0., look.shade))
                    .blur_radius(px(2. * zoom)),
                BoxShadow::new(px(0.), px(6. * zoom), hsla(0., 0., 0., look.shade))
                    .blur_radius(px(16. * zoom)),
            ];
            if selected && look.custom {
                // A second pixel outside the shell, not a thicker layout border. Neither
                // hover nor selection may shift the header, the editor or its sockets.
                shadows.push(
                    BoxShadow::new(px(0.), px(0.), style.accent.opacity(0.35))
                        .spread_radius(px(3. * socket_scale))
                        .blur_radius(px((8. * socket_scale).max(3.))),
                );
                shadows.push(BoxShadow::new(px(0.), px(0.), style.accent).spread_radius(px(1.)));
            } else if selected {
                shadows.push(
                    BoxShadow::new(px(0.), px(0.), style.accent.opacity(0.3)).spread_radius(px(3.)),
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
                .border_color(if selected { style.accent } else { style.border })
                // Let GPUI track the frontmost shell and invalidate on transitions only.
                .when(idle && !selected, |card| {
                    card.hover(|s| s.border_color(style.border.blend(style.ink.opacity(0.4))))
                })
                .text_color(style.ink)
                .shadow(shadows);
            root = root.child(match body {
                // Folded and composite faces select and drag as a unit, with no grip.
                None => card
                    .bg(if composite { style.card } else { tint })
                    .cursor_grab()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(on_press(&pane, header_press::<H>(id))),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(on_menu(&pane, node_menu::<H>(id))),
                    )
                    .child(header)
                    .when(composite && !overview_scale, |card| {
                        card.child(port_labels(host, node, frame, zoom))
                    }),
                Some(body) => {
                    let hit = (18. * zoom).clamp(12., MAX_GRIP);
                    let grip = grip(&pane, id, selected, zoom, &look, cx)
                        .absolute()
                        .right_0()
                        .bottom_0()
                        .size(px(hit));
                    card.bg(style.card)
                        // A child with its own menu consumes the secondary press first.
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(on_menu(&pane, node_menu::<H>(id))),
                        )
                        .child(
                            header
                                .rounded_t(header_radius)
                                .bg(tint)
                                .border_b_1()
                                .border_color(style.border)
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
                    .border_color(style.card)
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
                style.card
            };
            let mut ring = color;
            let mut halo = None;
            let mut alpha = 1.;
            let mut cursor = CursorStyle::Crosshair;
            match live {
                Some((p, candidate, home)) => {
                    if candidate == Some(ep) && p.valid {
                        (inner, ring) = (color, style.accent);
                        halo = Some((style.accent.opacity(0.45), 4.));
                    } else if candidate == Some(ep) {
                        (inner, ring) = (style.card, look.danger);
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
                    (inner, ring) = (color, style.accent);
                    halo = Some((style.accent.opacity(0.4), 3.5));
                    cursor = CursorStyle::OpenHand;
                }
                None => {}
            }
            // The hit squares can overlap at overview scale. Keep the live candidate
            // distinct instead of enlarging every socket under the pointer.
            let mut dot = div()
                .size(px(2. * r))
                .rounded_full()
                .border(px(2. * socket_scale))
                .border_color(ring)
                .bg(inner)
                .when(!overview_scale, |dot| {
                    dot.group_hover("gc-flow-socket", move |style| {
                        let grow = if look.custom { 2. } else { 3. };
                        style.size(px(2. * r + grow * socket_scale)).shadow(vec![
                            BoxShadow::new(px(0.), px(0.), color.opacity(0.35))
                                .spread_radius(px(3. * socket_scale)),
                        ])
                    })
                });
            if let Some((tint, spread)) = halo {
                dot = dot.shadow(vec![
                    BoxShadow::new(px(0.), px(0.), tint).spread_radius(px(spread * socket_scale)),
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
                .border_color(style.accent.opacity(0.8))
                .bg(style.accent.opacity(0.08)),
        );
    }
    let Some((map_size, inset)) = minimap else {
        return root;
    };
    root.child(
        div()
            .absolute()
            .right(px(inset.x))
            .bottom(px(inset.y))
            .w(px(map_size.x))
            .h(px(map_size.y))
            .overflow_hidden()
            .border_1()
            .when(look.custom, |map| {
                map.occlude()
                    .rounded_b(px(8.))
                    .border_color(style.ink.opacity(0.3))
                    .bg(style.pane)
            })
            .when(!look.custom, |map| {
                map.rounded(px(8.))
                    .border_color(style.border)
                    .bg(style.card.opacity(0.94))
            })
            .shadow(vec![
                BoxShadow::new(px(0.), px(4.), hsla(0., 0., 0., look.shade)).blur_radius(px(12.)),
            ])
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(on_press(
                    &pane,
                    move |host: &H, bounds, _: &MouseDownEvent| {
                        overview(host, bounds, minimap).map(|(map, _)| Press::Minimap(map))
                    },
                )),
            )
            // The overview has no menu, and the pane beneath must not open one either.
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            // The overview owns its wheel too: it must not zoom the canvas under it.
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, cx| {
                        paint_overview(&view, pane.bounds.get(), bounds, &look, window, cx)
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
    look: &Look,
    hovered: Option<EdgeId>,
    live: Option<Live>,
    window: &mut Window,
    cx: &mut App,
) {
    let cx: &App = cx;
    let host = view.read(cx);
    let (flow, state) = host.flow();
    let style = &look.style;
    let map = map_frame(extent(bounds), style.minimap);
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        grid(state, bounds, look, window);
        group_frames(host, bounds, look, window);
        let zoom = state.zoom();
        let width = style.wire_width * zoom;
        let width = if look.custom {
            width.max(1.)
        } else {
            width.clamp(1.25, 4.5)
        };
        let detail = if look.custom {
            (zoom / COMPACT).clamp(0.55, 1.)
        } else {
            1.
        };
        let midpoints = style.wire_midpoints && (!look.custom || zoom >= OVERVIEW);
        let area = query(state, Vec2::ZERO, extent(bounds), width + GLOW + 2.);
        let dot = |window: &mut Window, at: Vec2, radius: f32, color: Hsla| {
            let disk = Bounds::new(
                bounds.origin + point(px(at.x - radius), px(at.y - radius)),
                size(px(2. * radius), px(2. * radius)),
            );
            window.paint_quad(fill(disk, color).corner_radii(px(radius)));
        };
        let committed = |window: &mut Window, id, path: &EdgePath, width, color| {
            if !stroke(window, bounds, state, path, width, color, false) {
                return;
            }
            if midpoints {
                let at = state.screen(path.point_at(0.5));
                let radius = if look.custom { (5. * zoom).min(5.) } else { 5. };
                if look.custom {
                    dot(window, at, radius + detail, style.pane);
                }
                dot(window, at, radius, color);
            }
            if let Some(progress) = host.wire_progress(id) {
                pulse(
                    window, bounds, state, path, progress, color, style.pane, detail,
                );
            }
        };
        // The moving wire is drawn by its preview; the selected wire is drawn on top.
        let moving = live.and_then(|(p, ..)| p.wire.edge);
        let selected = state.selected_edge();
        let focused = selected.is_some() || !state.selection().is_empty();
        for (edge, path) in wires(host, area, moving) {
            let c = edge.connection;
            let color = wire_color(host, c, cx);
            let hot = Some(edge.id) == hovered;
            let chosen = Some(edge.id) == selected;
            let incident = state.selected(c.source.node) || state.selected(c.target.node);
            if look.custom {
                // Keep document/pick order. Stroke each casing directly under its own
                // centerline so even crossings between two wires of one type are legible.
                let (extra, alpha) = if live.is_some() {
                    (0., 0.4)
                } else if hot {
                    (2., 1.)
                } else if chosen {
                    (1.5, 1.)
                } else if incident {
                    (1., 1.)
                } else if focused {
                    (0., 0.36)
                } else {
                    (0., 1.)
                };
                let width = width + extra * detail;
                if live.is_none() && (chosen || hot) {
                    let glow = if chosen {
                        style.accent.opacity(0.45)
                    } else {
                        color.opacity(0.26)
                    };
                    stroke(
                        window,
                        bounds,
                        state,
                        &path,
                        width + 7. * detail,
                        glow,
                        false,
                    );
                }
                let casing = if extra > 0. { 3. } else { 2. };
                stroke(
                    window,
                    bounds,
                    state,
                    &path,
                    width + casing * detail,
                    style.pane,
                    false,
                );
                committed(window, edge.id, &path, width, color.opacity(alpha));
            } else if chosen {
                let glow = style.accent.opacity(0.3);
                stroke(window, bounds, state, &path, width + GLOW, glow, false);
                stroke(window, bounds, state, &path, width + 4., style.pane, false);
                committed(window, edge.id, &path, width + 1.5, color);
            } else {
                let lit = hot || incident;
                let alpha = match (live.is_some(), lit) {
                    (true, _) => 0.4,
                    (false, true) => 1.,
                    (false, false) => 0.8,
                };
                let width = if lit { width + 1. } else { width };
                committed(window, edge.id, &path, width, color.opacity(alpha));
            }
        }
        if let Some((p, candidate, _)) = live {
            let color = flow
                .handle(p.wire.fixed)
                .map_or(style.accent, |h| host.socket_color(h.socket, cx));
            let (color, dashed) = match candidate {
                Some(_) if p.valid => (color, false),
                Some(_) => (look.danger, true),
                None => (color.opacity(0.9), true),
            };
            let path = host
                .router(None)
                .route(state.world(p.start), state.world(p.end));
            if look.custom {
                stroke(
                    window,
                    bounds,
                    state,
                    &path,
                    width + 4. * detail,
                    style.pane,
                    dashed,
                );
            }
            stroke(window, bounds, state, &path, width + detail, color, dashed);
            if candidate.is_none() {
                let loose = match p.wire.fixed.role {
                    Role::Source => p.end,
                    Role::Target => p.start,
                };
                dot(window, loose, 4. * detail, color);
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
                    state.drag_over(flow, at, over_map(map, at));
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
            let through_map = over_map(map, at) && state.preview(flow).is_some();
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
    look: &Look,
    window: &mut Window,
    cx: &mut App,
) {
    let host = view.read(cx);
    let style = &look.style;
    let Some((map, world)) = overview(host, pane, style.minimap) else {
        return;
    };
    let (flow, state) = host.flow();
    let at = |world: Vec2| {
        let p = map.screen(world);
        pane.origin + point(px(p.x), px(p.y))
    };
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        let scene = host.scene();
        let frame = |node: &Node<H::N>| world_frame(flow, state, node);
        let project = |rect: Rect| Bounds::from_corners(at(rect.min), at(rect.max));
        let bins = match scene {
            Some(scene) => Cow::Borrowed(scene.overview()),
            None => Cow::Owned(overview_bins(
                flow.nodes().len(),
                world,
                flow.nodes().iter().map(frame),
            )),
        };
        let accent = style.accent.opacity(0.85);
        let ink = style.map_ink;
        if bins.is_empty() {
            // Groups as outlines beneath their contents, so children stay legible.
            for node in groups(flow, scene, None) {
                let border = if state.selected(node.id) {
                    accent
                } else {
                    style.ink.opacity(0.3)
                };
                window.paint_quad(quad(
                    project(frame(node)),
                    px(2.),
                    style.ink.opacity(0.05),
                    px(1.),
                    border,
                    BorderStyle::default(),
                ));
            }
            for node in flow.nodes().iter().filter(|n| n.shape != NodeShape::Group) {
                let color = if state.selected(node.id) { accent } else { ink };
                window.paint_quad(fill(project(frame(node)), color).corner_radii(px(2.)));
            }
        } else {
            for &rect in bins.iter() {
                window.paint_quad(fill(project(rect), ink));
            }
            // Highlight the actual selection above the coarse background. Bound this
            // layer too, even after selecting an entire large document with a marquee.
            let selected = state
                .selection()
                .iter()
                .filter_map(|&id| flow.node(id))
                .map(frame);
            let highlights = overview_bins(state.selection().len(), world, selected.clone());
            let highlight = |rect: Rect| {
                // Keep subpixel selections visible even on a very distant diagram.
                let half = rect.size() * (0.5 * map.scale);
                let half = point(px(half.x.max(1.5)), px(half.y.max(1.5)));
                let center = at(rect.center());
                window.paint_quad(quad(
                    Bounds::from_corners(center - half, center + half),
                    px(1.),
                    style.accent.opacity(0.25),
                    px(1.),
                    accent,
                    BorderStyle::default(),
                ));
            };
            if highlights.is_empty() {
                selected.for_each(highlight);
            } else {
                highlights.into_iter().for_each(highlight);
            }
        }
        let visible =
            Bounds::from_corners(at(state.world(Vec2::ZERO)), at(state.world(extent(pane))));
        let (radius, fill, width, border) = if look.custom {
            let white = hsla(0., 0., 1., 1.);
            (0., white.opacity(0.18), 2.5, white)
        } else {
            (
                3.,
                style.accent.opacity(0.08),
                1.5,
                style.accent.opacity(0.9),
            )
        };
        window.paint_quad(quad(
            visible,
            px(radius),
            fill,
            px(width),
            border,
            BorderStyle::default(),
        ));
    });
}

/// Translucent group frames, outermost first, behind the wires: a tinted body, a header
/// band and a border, accented when selected. Their elements only carry the title and grip.
fn group_frames<H: FlowHost>(host: &H, bounds: Bounds<Pixels>, look: &Look, window: &mut Window) {
    let (flow, state) = host.flow();
    let scene = host.scene();
    if scene.is_some_and(|scene| scene.groups().is_empty()) {
        return;
    }
    let zoom = state.zoom();
    let area = query(state, Vec2::ZERO, extent(bounds), 0.);
    let indices = scene.map(|scene| scene.nodes(area));
    let radius = (10. * zoom).clamp(4., 14.);
    for node in groups(flow, scene, indices.as_deref()) {
        let Some((at, frame)) = project(flow, state, node, area, scene.is_some()) else {
            continue;
        };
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
                look.style.accent
            } else {
                look.group_border
            },
            BorderStyle::default(),
        ));
    }
}

fn grid(state: &FlowState, bounds: Bounds<Pixels>, look: &Look, window: &mut Window) {
    let Some(pitch) = look.style.grid_pitch else {
        return;
    };
    let mut step = pitch * state.zoom();
    if !step.is_finite() || step <= 0. {
        return;
    }
    let min_gap = if look.custom { 4. } else { MIN_GAP };
    while step < min_gap {
        step *= 2.;
    }
    let color = look.style.grid;
    let shift = state.screen(Vec2::ZERO);
    let (ox, oy) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let scale = window.scale_factor();
    let snap = |v: f32| (v * scale).round() / scale;
    let start = shift.x.rem_euclid(step);
    let mut y = shift.y.rem_euclid(step);
    if look.custom {
        let mut x = start;
        while x < width {
            let line = Bounds::new(
                point(px(snap(ox + x)), bounds.origin.y),
                size(px(1.), bounds.size.height),
            );
            window.paint_quad(fill(line, color));
            x += step;
        }
        while y < height {
            let line = Bounds::new(
                point(bounds.origin.x, px(snap(oy + y))),
                size(bounds.size.width, px(1.)),
            );
            window.paint_quad(fill(line, color));
            y += step;
        }
        return;
    }
    let radius = if state.zoom() < 1. { 0.6 } else { 0.8 };
    while y < height {
        let mut x = start;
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

/// A transfer follows the same world path as the wire. It paints beneath the sockets
/// and has no hit target of its own. Only custom overview markers shrink.
fn pulse(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    state: &FlowState,
    path: &EdgePath,
    progress: f32,
    color: Hsla,
    pane: Hsla,
    detail: f32,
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
    let forward = delta * (step.signum() * detail / length);
    let side = Vec2::new(-forward.y, forward.x);
    let disk = |radius: f32| {
        let radius = radius * detail;
        Bounds::new(
            center - point(px(radius), px(radius)),
            size(px(2. * radius), px(2. * radius)),
        )
    };
    window.paint_quad(fill(disk(11.), color.opacity(0.25)).corner_radii(px(11. * detail)));
    window.paint_quad(quad(
        disk(7.5),
        px(7.5 * detail),
        pane,
        px(1.25 * detail),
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

#[cfg(test)]
mod tests {
    use super::{Vec2, map_frame, over_map, over_minimap};

    #[test]
    fn overview_excludes_only_its_visible_frame() {
        let pane = Vec2::new(900., 600.);
        let layout = Some((Vec2::new(314., 206.), Vec2::new(12., 76.)));
        let frame = map_frame(pane, layout);
        let inside = Vec2::new(580., 320.);
        let below = Vec2::new(800., 530.);
        assert!(over_map(frame, inside));
        assert!(!over_map(frame, below));
        assert!(over_minimap(pane, below));
        assert!(!over_map(map_frame(pane, None), inside));

        let clipped = map_frame(Vec2::new(200., 150.), layout);
        assert!(over_map(clipped, Vec2::ZERO));
        assert!(!over_map(clipped, Vec2::new(-1., 20.)));
        assert!(!over_map(clipped, Vec2::new(10., -1.)));
    }
}
