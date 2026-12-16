//! GPUI Kit graph element. The host owns its state, key labels and activation policy.

use std::hash::Hash;
use std::time::Instant;

use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, BoxShadow, ContentMask, Context, Corners, CursorStyle,
    DispatchPhase, Element, ElementId, Entity, Font, FontWeight, GlobalElementId, Hitbox,
    HitboxBehavior, Hsla, InspectorElementId, IntoElement, LayoutId, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement as _, PathBuilder, Pixels, Point, ScrollDelta,
    ScrollEvent, ShapedLine, SharedString, Size, Style, Styled as _, TextAlign, TextRun, Window,
    div, point, px, quad, relative, size, transparent_black,
};

use crate::{
    ACTIVE_RING, DIM_ALPHA, EDGE_WIDTH, FIT_MARGIN, GraphCursor, GraphScene, GraphState,
    HOT_EDGE_WIDTH, LABEL_FONT_SIZE, LABEL_GAP, LABEL_LINE_HEIGHT, LabelTone, NodeTone,
    STEP_BUDGET_MS, Vec2, WHEEL_PIXELS_PER_LINE,
};

/// Side of a label icon in front of a label, and the space after it.
const LABEL_ICON: f32 = 12.0;
const LABEL_ICON_GAP: f32 = 3.0;

/// Modern: spacing (px) of the dot field behind the graph and the radius of its dots.
const DOT_SPACING: f32 = 14.0;
const DOT_RADIUS: f32 = 1.0;
/// Modern: opacity of the dots (on the muted text colour).
const DOT_ALPHA: f32 = 0.22;
/// Modern: the accent glow behind the active node: its radius as a share of the canvas's shorter
/// side, its blur relative to that radius, and its opacity.
const GLOW_SHARE: f32 = 0.2;
const GLOW_BLUR: f32 = 0.75;
const GLOW_ALPHA: f32 = 0.11;
/// Modern: opacity of the ordinary edges and of the active node's edges, and the latter's width.
const EDGE_ALPHA: f32 = 0.22;
const CENTRE_EDGE_ALPHA: f32 = 0.5;
const CENTRE_EDGE_WIDTH: f32 = 1.2;
/// Modern: opacity of the first hop's fill (and of every node when the active node is not
/// shown), and of the farther nodes'.
const RELATED_ALPHA: f32 = 0.78;
const OUTER_ALPHA: f32 = 0.38;
/// Modern: the background-coloured stroke around a node and the active node's.
const NODE_STROKE: f32 = 1.5;
const CENTRE_STROKE: f32 = 2.0;
/// Modern: extra radius (px) of the active node, and the growth of the hovered node.
const CENTRE_GROWTH: f32 = 1.5;
const HOVER_GROWTH: f32 = 1.35;
/// Modern: the soft halo around the active node.
const HALO_BLUR: f32 = 6.0;
const HALO_SPREAD: f32 = 3.0;
const HALO_ALPHA: f32 = 0.35;
/// Modern: free space (px) kept between labels; a label that would come closer to a more
/// important one is left out.
const LABEL_CLEARANCE: f32 = 2.0;
/// Modern: the backdrop behind the active node's label: padding, corner radius and opacity.
const BACKDROP_PAD: f32 = 3.0;
const BACKDROP_RADIUS: f32 = 4.0;
const BACKDROP_ALPHA: f32 = 0.8;

/// Label priorities in Modern (lower is placed first and never left out up to
/// [`ALWAYS_LABELLED`]).
const PRIORITY_CENTRE: u8 = 0;
const PRIORITY_HOVERED: u8 = 1;
const ALWAYS_LABELLED: u8 = PRIORITY_HOVERED;
const PRIORITY_LIT: u8 = 2;
const PRIORITY_RELATED: u8 = 3;
const PRIORITY_OTHER: u8 = 4;

/// Throughput estimate for one canvas. Keep it next to the state across frames.
pub struct StepBudget {
    steps: usize,
}

impl Default for StepBudget {
    fn default() -> Self {
        Self { steps: 1 }
    }
}

impl StepBudget {
    fn record(&mut self, elapsed_ms: f64, settled: bool) {
        // A settled frame may have consumed fewer than the requested steps; do not
        // treat it (or an idle repaint) as a throughput sample.
        if settled {
            self.steps = 1;
        } else if elapsed_ms > 0.0 {
            self.steps = ((self.steps as f64 / elapsed_ms * STEP_BUDGET_MS) as usize).clamp(1, 256);
        }
    }
}

fn to_vec(p: Point<Pixels>) -> Vec2 {
    Vec2::new(f32::from(p.x), f32::from(p.y))
}

fn to_point(v: Vec2) -> Point<Pixels> {
    point(px(v.x), px(v.y))
}

/// Choose the presentation, independent of the current window's light/dark theme.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphStyle {
    /// Ring the active node and show all eligible labels.
    Classic,
    /// Dot field, centre halo, neighbour emphasis and collision-aware labels.
    #[default]
    Modern,
}

/// Bind a GPUI entity to a graph. The state stays in the entity so controls such as Fit
/// and external data updates operate on precisely the graph the user is interacting with.
pub trait GraphHost: Sized + 'static {
    type Key: Ord + Hash + Clone + 'static;

    fn graph_state(&self) -> &GraphState<Self::Key>;
    fn graph_mut(&mut self) -> (&mut GraphState<Self::Key>, &mut StepBudget);
    fn graph_label(&self, key: &Self::Key) -> SharedString;
    fn graph_activate(&mut self, key: Self::Key, window: &mut Window, cx: &mut Context<Self>);

    /// The node to emphasize independently of hover.
    fn graph_active(&self) -> Option<&Self::Key> {
        None
    }

    /// Optional inline decoration. The canvas lays it out and dims it with the label.
    fn graph_icon(
        &self,
        _key: &Self::Key,
        _size: Pixels,
        _color: Hsla,
        _cx: &App,
    ) -> Option<AnyElement> {
        None
    }

    /// Called when the measured canvas size changes, including the first layout.
    fn graph_resized(&mut self, _old: Vec2, _new: Vec2, _cx: &mut Context<Self>) {}
}

/// Classic theme colours of the graph, resolved once per frame.
struct GraphColors {
    node: Hsla,
    /// The active node's ring, the hovered node and the edges at it.
    accent: Hsla,
    edge: Hsla,
    label: Hsla,
    label_strong: Hsla,
}

impl GraphColors {
    fn node(&self, tone: NodeTone) -> Hsla {
        match tone {
            NodeTone::Hovered => self.accent,
            NodeTone::Normal => self.node,
            NodeTone::Dimmed => self.node.opacity(DIM_ALPHA),
        }
    }

    fn label(&self, tone: LabelTone) -> Hsla {
        match tone {
            LabelTone::Dimmed => self.label.opacity(DIM_ALPHA),
            LabelTone::Normal => self.label,
            LabelTone::Strong => self.label_strong,
        }
    }
}

/// Modern theme colours of the graph, resolved once per frame.
struct ModernColors {
    accent: Hsla,
    /// Node strokes, the bases under translucent nodes and the backdrop of the centre's label.
    surface: Hsla,
    text: Hsla,
    muted: Hsla,
}

impl ModernColors {
    fn new(theme: &Theme) -> Self {
        Self {
            accent: theme.primary,
            surface: theme.background,
            text: theme.foreground,
            muted: theme.muted_foreground,
        }
    }
}

/// One node resolved to theme colours.
struct NodeShape {
    centre: Vec2,
    radius: f32,
    fill: Hsla,
    /// Width and colour of the border inside the disc: Classic's ring around the active node,
    /// Modern's stroke.
    border: Option<(f32, Hsla)>,
    /// Modern: an opaque disc under the fill, so edges do not show through a translucent node.
    base: Option<Hsla>,
    /// Modern: the soft glow around the active node.
    halo: Option<Hsla>,
}

/// A label to paint: the node's name in `color` below it, after its icon when it has one.
struct NodeLabel {
    text: SharedString,
    color: Hsla,
    icon: Option<AnyElement>,
    centre: Vec2,
    radius: f32,
    /// Modern placement order (see [`PRIORITY_CENTRE`]); Classic places every label.
    priority: u8,
}

/// Modern: what is painted behind the graph.
struct Backdrop {
    dot: Hsla,
    glow: Hsla,
    glow_centre: Vec2,
    glow_radius: f32,
}

/// The projection already contains final node paint data, not a copy of the graph.
struct Scene {
    graph: GraphScene<NodeShape>,
    edge_color: Hsla,
    hot_edge_color: Hsla,
    centre_edge_color: Hsla,
    backdrop: Option<Backdrop>,
    label_backdrop_color: Hsla,
}

fn cursor_style(cursor: GraphCursor) -> CursorStyle {
    match cursor {
        GraphCursor::Arrow => CursorStyle::Arrow,
        GraphCursor::PointingHand => CursorStyle::PointingHand,
        GraphCursor::ClosedHand => CursorStyle::ClosedHand,
    }
}

fn label<V: GraphHost>(
    view: &V,
    key: &V::Key,
    shape: &NodeShape,
    color: Hsla,
    priority: u8,
    cx: &App,
) -> NodeLabel {
    NodeLabel {
        text: view.graph_label(key),
        color,
        icon: view.graph_icon(key, px(LABEL_ICON), color.opacity(1.), cx),
        centre: shape.centre,
        radius: shape.radius,
        priority,
    }
}

/// Classic: every node coloured by its tone, the active node ringed.
fn classic_scene<V: GraphHost>(
    view: &V,
    visible: Bounds<Pixels>,
    cx: &App,
) -> Option<(Scene, Vec<NodeLabel>)> {
    let theme = cx.theme();
    let colors = GraphColors {
        node: theme.foreground.opacity(0.7),
        accent: theme.primary,
        edge: theme.muted_foreground.opacity(0.45),
        label: theme.muted_foreground,
        label_strong: theme.foreground,
    };
    let mut labels = Vec::new();
    let graph = view
        .graph_state()
        .scene(view.graph_active(), false, |key, node| {
            let shape = NodeShape {
                centre: node.centre,
                radius: node.radius,
                fill: colors.node(node.tone),
                border: node.active.then_some((ACTIVE_RING, colors.accent)),
                base: None,
                halo: None,
            };
            if let Some(tone) = node.label
                && visible.contains(&to_point(node.centre))
            {
                labels.push(label(
                    view,
                    key,
                    &shape,
                    colors.label(tone),
                    PRIORITY_OTHER,
                    cx,
                ));
            }
            shape
        })?;
    let scene = Scene {
        edge_color: if graph.edges_dimmed {
            colors.edge.opacity(DIM_ALPHA)
        } else {
            colors.edge
        },
        hot_edge_color: colors.accent,
        centre_edge_color: colors.accent,
        backdrop: None,
        label_backdrop_color: transparent_black(),
        graph,
    };
    Some((scene, labels))
}

/// Modern: emphasize the active node and its direct neighbours, place higher-priority
/// labels first and paint a glow behind the active node on a dot field.
fn modern_scene<V: GraphHost>(
    view: &V,
    bounds: Bounds<Pixels>,
    visible: Bounds<Pixels>,
    cx: &App,
) -> Option<(Scene, Vec<NodeLabel>)> {
    let colors = ModernColors::new(cx.theme());
    let dim = |color: Hsla, dimmed: bool| {
        if dimmed {
            color.opacity(DIM_ALPHA)
        } else {
            color
        }
    };
    let state = view.graph_state();
    let active = view.graph_active();
    let has_centre =
        active.is_some_and(|key| state.graph().is_some_and(|g| g.index_of(key).is_some()));
    let mut glow_centre = to_vec(bounds.center());
    let mut labels = Vec::new();
    let graph = state.scene(active, true, |key, node| {
        if node.active {
            glow_centre = node.centre;
        }
        let hovered = node.tone == NodeTone::Hovered;
        let fill = if node.active || hovered {
            colors.accent
        } else if node.related || !has_centre {
            colors.accent.opacity(RELATED_ALPHA)
        } else {
            colors.accent.opacity(OUTER_ALPHA)
        };
        let dimmed = node.tone == NodeTone::Dimmed;
        let shape = NodeShape {
            centre: node.centre,
            radius: node_radius(node.radius, node.active, node.tone),
            fill: dim(fill, dimmed),
            border: Some((
                if node.active {
                    CENTRE_STROKE
                } else {
                    NODE_STROKE
                },
                colors.surface,
            )),
            base: Some(colors.surface),
            halo: (node.active && !dimmed).then(|| colors.accent.opacity(HALO_ALPHA)),
        };
        let tone = node
            .label
            .or_else(|| node.related.then_some(LabelTone::Normal));
        if let Some(tone) = tone
            && visible.contains(&to_point(node.centre))
        {
            let dimmed = tone == LabelTone::Dimmed;
            let (color, priority) = if node.active {
                (dim(colors.accent, dimmed), PRIORITY_CENTRE)
            } else if node.tone == NodeTone::Hovered {
                (colors.text, PRIORITY_HOVERED)
            } else {
                match tone {
                    LabelTone::Strong => (colors.text, PRIORITY_LIT),
                    _ if node.related => (dim(colors.text, dimmed), PRIORITY_RELATED),
                    _ => (dim(colors.muted, dimmed), PRIORITY_OTHER),
                }
            };
            labels.push(label(view, key, &shape, color, priority, cx));
        }
        shape
    })?;
    let shorter = f32::from(bounds.size.width).min(f32::from(bounds.size.height));
    let backdrop = Backdrop {
        dot: colors.muted.opacity(DOT_ALPHA),
        glow: colors.accent.opacity(GLOW_ALPHA),
        glow_centre,
        glow_radius: shorter * GLOW_SHARE,
    };
    let scene = Scene {
        edge_color: dim(colors.accent.opacity(EDGE_ALPHA), graph.edges_dimmed),
        hot_edge_color: colors.accent,
        centre_edge_color: dim(colors.accent.opacity(CENTRE_EDGE_ALPHA), graph.edges_dimmed),
        backdrop: Some(backdrop),
        label_backdrop_color: colors.surface.opacity(BACKDROP_ALPHA),
        graph,
    };
    Some((scene, labels))
}

/// Modern: the painted radius of a node of scene radius `radius`: the active node a little
/// larger, the hovered node grown.
fn node_radius(radius: f32, active: bool, tone: NodeTone) -> f32 {
    if active {
        radius + CENTRE_GROWTH
    } else if tone == NodeTone::Hovered {
        radius * HOVER_GROWTH
    } else {
        radius
    }
}

/// Shaped labels with their origins, the laid-out icons in front of them, and (Modern) the
/// backdrops behind the active node's label.
#[derive(Default)]
struct LaidOutLabels {
    lines: Vec<(ShapedLine, Point<Pixels>)>,
    icons: Vec<AnyElement>,
    backdrops: Vec<Bounds<Pixels>>,
}

/// Shape `labels` centred below their nodes. With `cull` (Modern) the labels are placed by
/// priority, the active node's semibold over a backdrop; one that would overlap a label placed
/// before it is left out unless its priority is at most [`ALWAYS_LABELLED`], and the result is
/// ordered so the most important label is painted last (on top).
fn lay_out_labels(
    mut labels: Vec<NodeLabel>,
    canvas: Option<Bounds<Pixels>>,
    footer: Option<Size<Pixels>>,
    font: &Font,
    window: &mut Window,
    cx: &mut App,
) -> LaidOutLabels {
    let cull = canvas.is_some();
    if cull {
        labels.sort_by(|a, b| {
            a.priority
                .cmp(&b.priority)
                .then(b.radius.total_cmp(&a.radius))
        });
    }
    let text_system = window.text_system().clone();
    let mut bold = font.clone();
    bold.weight = FontWeight::SEMIBOLD;
    let mut laid_out = LaidOutLabels::default();
    let mut placed: Vec<Bounds<Pixels>> = Vec::new();
    for label in labels {
        let centre_label = cull && label.priority == PRIORITY_CENTRE;
        let run = TextRun {
            len: label.text.len(),
            font: if centre_label {
                bold.clone()
            } else {
                font.clone()
            },
            color: label.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = [run];
        let mut line = text_system.shape_line(label.text.clone(), px(LABEL_FONT_SIZE), &runs, None);
        let icon_width = if label.icon.is_some() {
            px(LABEL_ICON + LABEL_ICON_GAP)
        } else {
            px(0.)
        };
        let mut origin = point(
            px(label.centre.x) - (icon_width + line.width) / 2.,
            px(label.centre.y + label.radius + LABEL_GAP),
        );
        if let Some(bounds) = canvas {
            let inset = px(6.);
            let max = ((bounds.size.width - inset * 2. - icon_width).max(px(0.))).min(px(160.));
            if line.width > max {
                let mut wrapper = cx
                    .text_system()
                    .line_wrapper(runs[0].font.clone(), px(LABEL_FONT_SIZE));
                let (text, runs) =
                    wrapper.truncate_line(label.text, max, "…", &runs, gpui_kit::TruncateFrom::End);
                line = text_system.shape_line(text, px(LABEL_FONT_SIZE), &runs, None);
                origin.x = px(label.centre.x) - (icon_width + line.width) / 2.;
            }
            let min_x = bounds.left() + inset;
            let max_x = bounds.right() - inset - icon_width - line.width;
            origin.x = origin.x.clamp(min_x, max_x.max(min_x));
            // Flip a low label above its node to avoid the footer or another label.
            let height = px(LABEL_LINE_HEIGHT);
            let edge = bounds.bottom()
                - footer
                    .filter(|area| origin.x < bounds.left() + area.width)
                    .map_or(inset, |area| area.height);
            let below = Bounds::new(origin, size(icon_width + line.width, height));
            let above = px(label.centre.y - label.radius - LABEL_GAP) - height;
            if above >= bounds.top() + inset
                && (below.bottom() > edge || placed.iter().any(|b| b.intersects(&below)))
            {
                origin.y = above;
            }
            let extent = Bounds::new(origin, size(icon_width + line.width, px(LABEL_LINE_HEIGHT)));
            let clear = extent.dilate(px(LABEL_CLEARANCE));
            if label.priority > ALWAYS_LABELLED && placed.iter().any(|b| b.intersects(&clear)) {
                continue;
            }
            placed.push(extent);
            if centre_label {
                laid_out.backdrops.push(extent.dilate(px(BACKDROP_PAD)));
            }
        }
        if let Some(icon) = label.icon {
            // Dimmed with the label; a default-coloured symbol takes the label's colour.
            let mut element = div()
                .size(px(LABEL_ICON))
                .opacity(label.color.a)
                .child(icon)
                .into_any_element();
            let top = origin.y + px((LABEL_LINE_HEIGHT - LABEL_ICON) / 2.);
            element.prepaint_as_root(
                point(origin.x, top),
                size(px(LABEL_ICON), px(LABEL_ICON)).map(AvailableSpace::Definite),
                window,
                cx,
            );
            laid_out.icons.push(element);
        }
        laid_out
            .lines
            .push((line, point(origin.x + icon_width, origin.y)));
    }
    if cull {
        laid_out.lines.reverse();
        laid_out.icons.reverse();
    }
    laid_out
}

/// A full-size graph canvas. Keeps gestures captured through a drag, wakes frames only
/// while the simulation moves, and forwards clicks by key to [`GraphHost::graph_activate`].
pub struct GraphElement<V: GraphHost> {
    view: Entity<V>,
    style: GraphStyle,
    footer: Option<Size<Pixels>>,
}

impl<V: GraphHost> GraphElement<V> {
    pub fn new(view: Entity<V>) -> Self {
        Self {
            view,
            style: GraphStyle::default(),
            footer: None,
        }
    }

    pub fn style(mut self, style: GraphStyle) -> Self {
        self.style = style;
        self
    }

    /// Keep Modern labels clear of a bottom-left overlay, such as a count caption.
    pub fn reserve_bottom_left(mut self, area: Size<Pixels>) -> Self {
        self.footer = Some(area);
        self
    }
}

pub struct GraphPrepaint {
    hitbox: Hitbox,
    scene: Option<Scene>,
    labels: LaidOutLabels,
}

impl<V: GraphHost> Element for GraphElement<V> {
    type RequestLayoutState = ();
    type PrepaintState = GraphPrepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let origin = to_vec(bounds.center());
        let viewport = Vec2::new(f32::from(bounds.size.width), f32::from(bounds.size.height));
        let settled = self.view.update(cx, |view, cx| {
            let (state, budget) = view.graph_mut();
            let old = state.viewport();
            state.set_viewport(origin, viewport);
            let settled = if state.is_animating() {
                let start = Instant::now();
                let settled = state.advance_steps(budget.steps);
                budget.record(start.elapsed().as_secs_f64() * 1000.0, settled);
                settled
            } else {
                true
            };
            if old != viewport {
                view.graph_resized(old, viewport, cx);
            }
            settled
        });
        if !settled {
            window.request_animation_frame();
        }
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let view = self.view.read(cx);
        let visible = bounds.dilate(px(FIT_MARGIN * 4.0));
        let projection = match self.style {
            GraphStyle::Classic => classic_scene(view, visible, cx),
            GraphStyle::Modern => modern_scene(view, bounds, visible, cx),
        };
        let Some((scene, labels)) = projection else {
            return GraphPrepaint {
                hitbox,
                scene: None,
                labels: LaidOutLabels::default(),
            };
        };
        let font = window.text_style().font();
        let canvas = (self.style == GraphStyle::Modern).then_some(bounds);
        let labels = lay_out_labels(labels, canvas, self.footer, &font, window, cx);
        GraphPrepaint {
            hitbox,
            scene: Some(scene),
            labels,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(scene) = prepaint.scene.take() else {
            return;
        };
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if let Some(backdrop) = &scene.backdrop {
                paint_backdrop(backdrop, bounds, window);
            }
            paint_edges(&scene.graph.edges, EDGE_WIDTH, scene.edge_color, window);
            paint_edges(
                &scene.graph.centre_edges,
                CENTRE_EDGE_WIDTH,
                scene.centre_edge_color,
                window,
            );
            paint_edges(
                &scene.graph.hot_edges,
                HOT_EDGE_WIDTH,
                scene.hot_edge_color,
                window,
            );
            for node in &scene.graph.nodes {
                paint_node(node, window);
            }
            for backdrop in &prepaint.labels.backdrops {
                window.paint_quad(quad(
                    *backdrop,
                    Corners::all(px(BACKDROP_RADIUS)),
                    scene.label_backdrop_color,
                    px(0.),
                    transparent_black(),
                    Default::default(),
                ));
            }
            for (line, origin) in &prepaint.labels.lines {
                if let Err(err) = line.paint(
                    *origin,
                    px(LABEL_LINE_HEIGHT),
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                ) {
                    log::warn!("could not paint a graph label: {err}");
                }
            }
            for icon in &mut prepaint.labels.icons {
                icon.paint(window, cx);
            }
        });

        let hitbox = prepaint.hitbox.clone();
        window.set_cursor_style(cursor_style(scene.graph.cursor), &hitbox);

        let view = self.view.clone();
        let target = hitbox.clone();
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble
                || event.button != MouseButton::Left
                || !target.is_hovered(window)
            {
                return;
            }
            window.capture_pointer(target.id);
            view.update(cx, |view, cx| {
                view.graph_mut().0.mouse_down(to_vec(event.position));
                cx.notify();
            });
            cx.stop_propagation();
        });

        let view = self.view.clone();
        let target = hitbox.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble {
                return;
            }
            let held = event.pressed_button == Some(MouseButton::Left);
            // gpui releases the capture only on a mouse up, which an off-window release skips;
            // while captured the canvas counts as hovered wherever the pointer is.
            if !held && window.captured_hitbox() == Some(target.id) {
                window.release_pointer();
            }
            let over = target.is_hovered(window);
            view.update(cx, |view, cx| {
                if view
                    .graph_mut()
                    .0
                    .mouse_move(to_vec(event.position), over, held)
                {
                    cx.notify();
                }
            });
        });

        let view = self.view.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                return;
            }
            let clicked = view.update(cx, |view, cx| {
                // Every release reaches this listener; only a press on the canvas counts.
                if !view.graph_state().is_pressed() {
                    return None;
                }
                cx.notify();
                view.graph_mut().0.mouse_up(to_vec(event.position))
            });
            if let Some(key) = clicked {
                view.update(cx, |view, cx| view.graph_activate(key, window, cx));
            }
        });

        let view = self.view.clone();
        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || !hitbox.should_handle_scroll(window) {
                return;
            }
            let lines = match event.delta {
                ScrollDelta::Lines(delta) => delta.y,
                ScrollDelta::Pixels(delta) => f32::from(delta.y) / WHEEL_PIXELS_PER_LINE,
            };
            if lines != 0.0 {
                view.update(cx, |view, cx| {
                    view.graph_mut().0.scroll(to_vec(event.position), lines);
                    cx.notify();
                });
            }
            cx.stop_propagation();
        });
    }
}

/// The disc of a node centred at `centre` with `radius`.
fn disc(centre: Vec2, radius: Pixels) -> Bounds<Pixels> {
    Bounds::new(
        to_point(centre) - point(radius, radius),
        size(radius * 2., radius * 2.),
    )
}

/// Modern: the glow behind the active node, then the dot field.
fn paint_backdrop(backdrop: &Backdrop, bounds: Bounds<Pixels>, window: &mut Window) {
    if backdrop.glow_radius > 0.0 {
        let radius = px(backdrop.glow_radius);
        window.paint_drop_shadows(
            disc(backdrop.glow_centre, radius),
            Corners::all(radius),
            &[BoxShadow::new(px(0.), px(0.), backdrop.glow).blur_radius(radius * GLOW_BLUR)],
        );
    }
    let (spacing, radius) = (px(DOT_SPACING), px(DOT_RADIUS));
    let mut y = bounds.origin.y + spacing / 2.;
    while y < bounds.bottom() {
        let mut x = bounds.origin.x + spacing / 2.;
        while x < bounds.right() {
            window.paint_quad(quad(
                Bounds::new(
                    point(x - radius, y - radius),
                    size(radius * 2., radius * 2.),
                ),
                Corners::all(radius),
                backdrop.dot,
                px(0.),
                transparent_black(),
                Default::default(),
            ));
            x += spacing;
        }
        y += spacing;
    }
}

/// A node: its halo and base (Modern), then the filled disc with its border.
fn paint_node(node: &NodeShape, window: &mut Window) {
    let radius = px(node.radius);
    let bounds = disc(node.centre, radius);
    if let Some(halo) = node.halo {
        window.paint_drop_shadows(
            bounds,
            Corners::all(radius),
            &[BoxShadow::new(px(0.), px(0.), halo)
                .blur_radius(px(HALO_BLUR))
                .spread_radius(px(HALO_SPREAD))],
        );
    }
    if let Some(base) = node.base {
        window.paint_quad(quad(
            bounds,
            Corners::all(radius),
            base,
            px(0.),
            transparent_black(),
            Default::default(),
        ));
    }
    let (border, border_color) = match node.border {
        Some((width, color)) => (px(width), color),
        None => (px(0.), transparent_black()),
    };
    window.paint_quad(quad(
        bounds,
        Corners::all(radius),
        node.fill,
        border,
        border_color,
        Default::default(),
    ));
}

/// Stroke `segments` as one path.
fn paint_edges(segments: &[(Vec2, Vec2)], width: f32, color: Hsla, window: &mut Window) {
    if segments.is_empty() {
        return;
    }
    let mut path = PathBuilder::stroke(px(width));
    for &(a, b) in segments {
        path.move_to(to_point(a));
        path.line_to(to_point(b));
    }
    match path.build() {
        Ok(path) => window.paint_path(path, color),
        Err(err) => log::warn!("could not build the graph edges: {err}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_budget_uses_measured_throughput_and_resets_after_settling() {
        let mut budget = StepBudget::default();
        budget.record(STEP_BUDGET_MS / 4.0, false);
        assert_eq!(budget.steps, 4);
        budget.record(STEP_BUDGET_MS * 2.0, false);
        assert_eq!(budget.steps, 2);
        budget.record(0.0, false);
        assert_eq!(budget.steps, 2);
        budget.record(0.000_001, false);
        assert_eq!(budget.steps, 256);
        budget.record(10_000.0, false);
        assert_eq!(budget.steps, 1);
        budget.record(STEP_BUDGET_MS / 8.0, false);
        assert_eq!(budget.steps, 8);
        budget.record(0.000_001, true);
        assert_eq!(budget.steps, 1);
    }
}
