//! Native GPUI Kit surface for a [`Flow`]: projected node cards around host bodies,
//! connection handles, Bézier edges and a dot grid, clipped to a pane that fills its parent.
//!
//! Every frame registers fresh listeners that read the host's state at event time, so no
//! listener keeps a stale document, viewport or pane origin.

use std::{cell::Cell, rc::Rc};

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, BoxShadow, ContentMask, DispatchPhase, Entity, FontWeight, Hsla,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, Pixels, Point,
    ScrollDelta, ScrollEvent, SharedString, Window, canvas, div, fill, hsla, point, px, size,
};

use crate::{EditRequest, Endpoint, Flow, FlowState, HANDLE_RADIUS, Node, Press, Vec2};

/// Title grip height in world units.
pub const HEADER_HEIGHT: f32 = 40.;
/// Grid pitch in world units, doubled until dots are at least `MIN_GAP` logical px apart.
const GRID: f32 = 24.;
const MIN_GAP: f32 = 18.;

/// Implement on the view that owns one document and one view of it.
pub trait FlowHost: Sized + 'static {
    type N: 'static;
    type E: 'static;

    fn flow(&self) -> (&Flow<Self::N, Self::E>, &FlowState);
    fn flow_mut(&mut self) -> (&Flow<Self::N, Self::E>, &mut FlowState);
    /// Called after the view borrow is released. Accept with `Flow::apply` or drop it.
    fn request(&mut self, request: EditRequest, window: &mut Window, cx: &mut Context<Self>);
    fn title(&self, node: &Node<Self::N>) -> SharedString;
    /// A native body laid out in the card below the header. `zoom` scales its world units.
    fn body(
        &self,
        node: &Node<Self::N>,
        zoom: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement;
}

#[derive(Clone, Copy)]
struct Look {
    pane: Hsla,
    card: Hsla,
    header: Hsla,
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
        Self {
            pane: theme.background.blend(theme.muted.opacity(0.45)),
            card: theme.background,
            header: theme.background.blend(theme.muted.opacity(0.6)),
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

fn local(origin: Point<Pixels>, position: Point<Pixels>) -> Vec2 {
    let d = position - origin;
    Vec2::new(f32::from(d.x), f32::from(d.y))
}

/// A clipped pane that fills its parent. The host owns focus, Escape and deactivation.
pub fn flow_element<H: FlowHost>(
    host: &H,
    window: &mut Window,
    cx: &mut Context<H>,
) -> impl IntoElement + use<H> {
    let (flow, state) = host.flow();
    let zoom = state.zoom();
    let look = Look::new(cx);
    let view = cx.entity();
    // Written in prepaint of this frame, read only by this frame's listeners.
    let origin = Rc::new(Cell::new(Point::default()));
    let press = |owner: Press| {
        let origin = origin.clone();
        move |host: &mut H, e: &MouseDownEvent, _: &mut Window, cx: &mut Context<H>| {
            let (flow, state) = host.flow_mut();
            state.press(flow, owner, local(origin.get(), e.position));
            if !matches!(owner, Press::Pane) {
                cx.stop_propagation();
            }
            cx.notify();
        }
    };

    let mut pane = div()
        .id(("gc-flow", view.entity_id()))
        .relative()
        .size_full()
        .overflow_hidden()
        .bg(look.pane)
        // Bubbles on so the host can take focus; cards and handles stop it first.
        .on_mouse_down(MouseButton::Left, cx.listener(press(Press::Pane)))
        .on_scroll(cx.listener({
            let origin = origin.clone();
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
                state.zoom_at(local(origin.get(), e.position), zoom);
                cx.stop_propagation();
                cx.notify();
            }
        }))
        .child(
            canvas(
                {
                    let origin = origin.clone();
                    move |bounds, _, _| origin.set(bounds.origin)
                },
                move |bounds, (), window, cx| paint(&view, bounds, look, window, cx),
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
    let mut handles = Vec::new();
    for node in flow.nodes() {
        let world = state.position(flow, node);
        let at = state.screen(world);
        let frame = node.size * zoom;
        if at.x - r > width
            || at.y - r > height
            || at.x + frame.x + r < 0.
            || at.y + frame.y + r < 0.
        {
            continue;
        }
        let moving = world != node.position;
        let header = div()
            .flex_none()
            .h(px(HEADER_HEIGHT * zoom))
            .flex()
            .items_center()
            .gap(px(8. * zoom))
            .px(px(12. * zoom))
            .bg(look.header)
            .border_b_1()
            .border_color(look.border)
            .cursor_grab()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(press(Press::Header(node.id))),
            )
            .child(
                div()
                    .flex_none()
                    .size(px(8. * zoom))
                    .rounded_full()
                    .bg(look.accent),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(13. * zoom))
                    .line_height(px(18. * zoom))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(host.title(node)),
            );
        let body = host.body(node, zoom, window, cx);
        pane = pane.child(
            div()
                .id(("gc-flow-node", node.id.0))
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
                .border_color(if moving { look.accent } else { look.border })
                .bg(look.card)
                .text_color(look.ink)
                .shadow(vec![
                    BoxShadow::new(px(0.), px(zoom), hsla(0., 0., 0., look.shade))
                        .blur_radius(px(2. * zoom)),
                    BoxShadow::new(
                        px(0.),
                        px(zoom * if moving { 10. } else { 6. }),
                        hsla(0., 0., 0., look.shade),
                    )
                    .blur_radius(px(zoom * if moving { 24. } else { 16. })),
                ])
                // The body keeps its own input; a bare press on the card never pans.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(header)
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .child(body),
                ),
        );
        for handle in &node.handles {
            let ep = Endpoint {
                node: node.id,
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
            let accent = look.accent;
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
                    .cursor(gpui_kit::CursorStyle::Crosshair)
                    .hover(move |style| style.border_color(accent))
                    .on_mouse_down(MouseButton::Left, cx.listener(press(Press::Handle(ep)))),
            );
        }
    }
    pane.children(handles)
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
    let (flow, state) = view.read(cx).flow();
    let zoom = state.zoom();
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        grid(state, bounds, look.dot, window);
        let width = (1.5 * zoom).max(1.);
        for edge in flow.edges() {
            let c = edge.connection;
            if let (Some(a), Some(b)) = (state.anchor(flow, c.source), state.anchor(flow, c.target))
            {
                stroke(window, bounds, bezier(a, b, zoom), width, look.edge, false);
            }
        }
        if let Some(p) = state.preview(flow).filter(|p| p.start != p.end) {
            let (color, dashed) = match (p.candidate, p.valid) {
                (Some(_), true) => (look.accent, false),
                (Some(_), false) => (look.danger, true),
                (None, _) => (look.accent.opacity(0.75), true),
            };
            let curve = bezier(p.start, p.end, zoom);
            stroke(window, bounds, curve, (2. * zoom).max(1.5), color, dashed);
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

// Translated from xyflow `packages/system/src/utils/edges/bezier-edge.ts` at
// a50bf035631cc993177a5d93745363433bba71ab.

/// Adapted from xyflow's `getBezierPath` (MIT, see LICENSE-xyflow), right-hand source to left-hand
/// target, solved in world units so the curve shape is independent of zoom.
fn bezier(a: Vec2, b: Vec2, zoom: f32) -> [Vec2; 4] {
    let d = (b.x - a.x) / zoom;
    let offset = zoom
        * if d >= 0. {
            0.5 * d
        } else {
            0.25 * 25. * (-d).sqrt()
        };
    [
        a,
        Vec2::new(a.x + offset, a.y),
        Vec2::new(b.x - offset, b.y),
        b,
    ]
}

fn stroke(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    curve: [Vec2; 4],
    width: f32,
    color: Hsla,
    dashed: bool,
) {
    // A cubic lies within its control hull, so this never culls a visible curve.
    let (w, h, m) = (
        f32::from(bounds.size.width),
        f32::from(bounds.size.height),
        width + 2.,
    );
    if curve.iter().all(|p| p.x < -m)
        || curve.iter().all(|p| p.y < -m)
        || curve.iter().all(|p| p.x > w + m)
        || curve.iter().all(|p| p.y > h + m)
    {
        return;
    }
    let at = |p: Vec2| bounds.origin + point(px(p.x), px(p.y));
    let mut path = PathBuilder::stroke(px(width));
    if dashed {
        path = path.dash_array(&[px(6.), px(4.)]);
    }
    let [a, b, c, d] = curve;
    path.move_to(at(a));
    path.cubic_bezier_to(at(d), at(b), at(c));
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}
