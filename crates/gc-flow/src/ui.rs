//! Native GPUI Kit surface for a [`Flow`]: registered node bodies in projected cards, selection,
//! resize grips, routed edges, a selection rectangle, an overview map and a dot grid, clipped
//! to a pane that fills its parent.
//!
//! Every frame registers fresh listeners. They read the host's state and the pane bounds
//! captured in this frame's prepaint at event time, so no listener keeps a stale document,
//! viewport or pane.

use std::{cell::Cell, rc::Rc};

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    App, BorderStyle, Bounds, BoxShadow, ContentMask, CursorStyle, DispatchPhase, Entity,
    FocusHandle, FontWeight, Hsla, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PathBuilder, Pixels, Point, ScrollDelta, ScrollEvent, Window, canvas, div, fill, hsla, point,
    px, quad, size,
};

use crate::{
    Edge, EdgePath, EdgeRouter, EditRequest, Endpoint, Flow, FlowState, HANDLE_RADIUS,
    HEADER_HEIGHT, MiniMap, NodeRegistry, Press, Rect, Segment, Vec2,
};

/// Grid pitch in world units, doubled until dots are at least `MIN_GAP` logical px apart.
const GRID: f32 = 24.;
const MIN_GAP: f32 = 18.;
/// Overview size and its inset from the pane's lower right corner, in logical px.
const MAP: Vec2 = Vec2::new(184., 124.);
const MAP_INSET: f32 = 12.;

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
    /// Taken by presses on the background, headers, handles, grips and overview, so keys
    /// such as Delete and Escape reach the host. Bodies keep their own focus.
    fn focus_handle(&self) -> &FocusHandle;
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
    shade: f32,
}

impl Look {
    fn new(cx: &App) -> Self {
        let theme = cx.theme();
        let dark = theme.is_dark();
        let header = theme.background.blend(theme.muted.opacity(0.6));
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
            shade: if dark { 0.4 } else { 0.08 },
        }
    }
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
    let corner = size - Vec2::new(MAP_INSET, MAP_INSET);
    MiniMap::new(world, viewport, Rect::new(corner - MAP, corner), size)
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

    let mut root = div()
        .id(("gc-flow", view.entity_id()))
        .relative()
        .size_full()
        .overflow_hidden()
        .bg(look.pane)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(on_press(&pane, |_: &H, _, e: &MouseDownEvent| {
                Some(if e.modifiers.shift {
                    Press::Marquee
                } else {
                    Press::Pane
                })
            })),
        )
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
                    move |bounds, (), window, cx| paint(&view, bounds, look, window, cx)
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        );

    // The pane lies inside the window, so this culls conservatively without last frame's size.
    let viewport = window.viewport_size();
    let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
    let preview = state.preview(flow).filter(|p| p.start != p.end);
    let r = HANDLE_RADIUS;
    // Legible at 50%: text and insets stop shrinking before the header does.
    let font = (13. * zoom).clamp(10., 22.);
    let mut handles = Vec::new();
    for node in flow.nodes() {
        let at = state.screen(state.position(flow, node));
        let frame = state.size(flow, node) * zoom;
        if at.x - r > width
            || at.y - r > height
            || at.x + frame.x + r < 0.
            || at.y + frame.y + r < 0.
        {
            continue;
        }
        let id = node.id;
        let selected = state.selected(id);
        let content = host.registry().render(host, node, zoom, frame, window, cx);
        let header = div()
            .flex_none()
            .h(px(HEADER_HEIGHT * zoom))
            .flex()
            .items_center()
            .gap(px((8. * zoom).max(5.)))
            .px(px((12. * zoom).max(7.)))
            .rounded_t(px(10. * zoom - 1.))
            .bg(if selected { look.chosen } else { look.header })
            .border_b_1()
            .border_color(look.border)
            .cursor_grab()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(on_press(&pane, move |_: &H, _, e: &MouseDownEvent| {
                    Some(if e.modifiers.shift {
                        Press::Toggle(id)
                    } else {
                        Press::Header(id)
                    })
                })),
            )
            .child(
                div()
                    .flex_none()
                    .size(px((8. * zoom).max(5.)))
                    .rounded_full()
                    .bg(look.accent),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(font))
                    .line_height(px(font * 1.25))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(content.title),
            );
        let (hit, mark, inset) = (
            (18. * zoom).clamp(12., 28.),
            (8. * zoom).clamp(6., 12.),
            (5. * zoom).clamp(3., 8.),
        );
        let accent = look.accent;
        let grip = div()
            .absolute()
            .right_0()
            .bottom_0()
            .size(px(hit))
            .group("gc-flow-grip")
            .cursor(CursorStyle::ResizeUpLeftDownRight)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(on_press(&pane, move |_: &H, _, _: &MouseDownEvent| {
                    Some(Press::Resize(id))
                })),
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
            );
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
        root = root.child(
            div()
                .id(("gc-flow-node", id.0))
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
                .bg(look.card)
                .text_color(look.ink)
                .shadow(shadows)
                // The body keeps its own input and focus; a bare press on the card never pans.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(header)
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .child(content.body),
                )
                .child(grip),
        );
        for handle in &node.handles {
            let ep = Endpoint {
                node: id,
                role: handle.role,
                key: handle.key,
            };
            let Some(c) = state.anchor(flow, ep) else {
                continue;
            };
            let (inner, ring) = match preview {
                Some(p) if p.candidate == Some(ep) && p.valid => (look.accent, look.accent),
                Some(p) if p.candidate == Some(ep) => (look.card, look.danger),
                _ => (look.card, look.edge),
            };
            handles.push(
                div()
                    .absolute()
                    .left(px(c.x - r))
                    .top(px(c.y - r))
                    .size(px(2. * r))
                    .rounded_full()
                    .border_2()
                    .border_color(ring)
                    .bg(inner)
                    .cursor(CursorStyle::Crosshair)
                    .hover(move |style| style.border_color(accent))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(on_press(&pane, move |_: &H, _, _: &MouseDownEvent| {
                            Some(Press::Handle(ep))
                        })),
                    ),
            );
        }
    }
    root = root.children(handles);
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

/// Paint world-aligned grid, edges and the connection preview, then register root
/// listeners so a gesture follows the pointer anywhere and ends exactly once.
fn paint<H: FlowHost>(
    view: &Entity<H>,
    bounds: Bounds<Pixels>,
    look: Look,
    window: &mut Window,
    cx: &mut App,
) {
    let host = view.read(cx);
    let (flow, state) = host.flow();
    let zoom = state.zoom();
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        grid(state, bounds, look.dot, window);
        let width = (1.5 * zoom).max(1.);
        for edge in flow.edges() {
            let c = edge.connection;
            let (Some(a), Some(b)) = (
                state.world_anchor(flow, c.source),
                state.world_anchor(flow, c.target),
            ) else {
                continue;
            };
            let path = host.router(Some(edge)).route(a, b);
            let color = if state.selected(c.source.node) || state.selected(c.target.node) {
                look.accent.opacity(0.85)
            } else {
                look.edge
            };
            stroke(window, bounds, state, &path, width, color, false);
        }
        if let Some(p) = state.preview(flow).filter(|p| p.start != p.end) {
            let (color, dashed) = match (p.candidate, p.valid) {
                (Some(_), true) => (look.accent, false),
                (Some(_), false) => (look.danger, true),
                (None, _) => (look.accent.opacity(0.75), true),
            };
            let path = host
                .router(None)
                .route(state.world(p.start), state.world(p.end));
            stroke(
                window,
                bounds,
                state,
                &path,
                (2. * zoom).max(1.5),
                color,
                dashed,
            );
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
                    state.drag(flow, local(origin, e.position));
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
            let request = if bounds.contains(&e.position) {
                state.release(flow, local(origin, e.position))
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
        for node in flow.nodes() {
            let min = state.position(flow, node);
            let frame = Bounds::from_corners(at(min), at(min + state.size(flow, node)));
            let color = if state.selected(node.id) {
                look.accent.opacity(0.85)
            } else {
                look.ink.opacity(0.22)
            };
            window.paint_quad(fill(frame, color).corner_radii(px(2.)));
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

/// Project a world path and stroke its typed segments. Culls by the router's conservative
/// world bounds, never by the visibility of the endpoints.
fn stroke(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    state: &FlowState,
    path: &EdgePath,
    width: f32,
    color: Hsla,
    dashed: bool,
) {
    let (size, m) = (extent(bounds), width + 2.);
    let (lo, hi) = (state.screen(path.bounds.min), state.screen(path.bounds.max));
    if hi.x < -m || hi.y < -m || lo.x > size.x + m || lo.y > size.y + m {
        return;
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
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}
