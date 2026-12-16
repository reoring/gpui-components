//! Layout, camera, pointer handling and renderer-independent scene projection.

use std::hash::Hash;

use serde::{Deserialize, Serialize};

use crate::{ForceLayout, Graph, Vec2};

/// User zoom range relative to the fitted view.
const MIN_ZOOM: f32 = 0.2;
const MAX_ZOOM: f32 = 5.0;
/// Zoom factor per wheel line.
const ZOOM_STEP: f32 = 1.15;
/// Pointer travel (px) between press and release below which a press is a click, not a drag.
pub const CLICK_SLOP: f32 = 4.0;
/// Space (px) kept free around the fitted layout, room for the labels.
pub const FIT_MARGIN: f32 = 40.0;
/// Smallest layout extent (units) fitted into the viewport, so one or two nodes are not blown
/// up; about two edge lengths of the layout.
const MIN_FIT_EXTENT: f32 = 120.0;
/// Largest fitted scale (px per layout unit).
const MAX_FIT_SCALE: f32 = 2.0;
/// From this user zoom on every node is labelled.
const LABEL_ZOOM: f32 = 1.5;
/// Graphs with at most this many nodes are labelled at any zoom.
const LABEL_ALL_NODES: usize = 24;
/// Extra radius (px) around a node that still hits it.
const HIT_SLOP: f32 = 3.0;

/// Time (ms) spent stepping the layout per animation frame while it is still moving (at least
/// one step is taken).
pub const STEP_BUDGET_MS: f64 = 8.0;
/// Pixels of a precise (trackpad) scroll that count as one wheel line.
pub const WHEEL_PIXELS_PER_LINE: f32 = 50.0;
/// Opacity of the nodes, edges and labels outside the hovered node's neighbourhood.
pub const DIM_ALPHA: f32 = 0.35;
pub const LABEL_FONT_SIZE: f32 = 11.0;
pub const LABEL_LINE_HEIGHT: f32 = 14.0;
/// Space between a node and its label.
pub const LABEL_GAP: f32 = 3.0;
pub const EDGE_WIDTH: f32 = 1.0;
/// Width of the edges at the hovered node.
pub const HOT_EDGE_WIDTH: f32 = 1.5;
/// Width of the ring around the active node.
pub const ACTIVE_RING: f32 = 2.0;

/// On-screen radius (px) of a node with `degree` links.
fn node_radius(degree: usize) -> f32 {
    4.0 + 2.0 * (degree as f32).sqrt()
}

/// Whether a press released at `up` after going down at `down` is a click rather than a drag.
fn is_click(down: Vec2, up: Vec2) -> bool {
    (up - down).length() < CLICK_SLOP
}

/// World (layout units) ↔ screen (painter px) mapping:
/// `screen = (world - centre) * zoom * scale + origin + pan`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Transform {
    /// World point shown at the viewport centre before panning.
    centre: Vec2,
    /// Pixels per layout unit that fit the layout into the viewport.
    scale: f32,
    /// The user's zoom on top of `scale` (1 = fitted), within `MIN_ZOOM..=MAX_ZOOM`.
    zoom: f32,
    /// The user's pan in pixels.
    pan: Vec2,
    /// Centre of the viewport in the painter's coordinates.
    origin: Vec2,
    /// Size of the viewport in pixels.
    viewport: Vec2,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            centre: Vec2::ZERO,
            scale: 1.0,
            zoom: 1.0,
            pan: Vec2::ZERO,
            origin: Vec2::ZERO,
            viewport: Vec2::ZERO,
        }
    }
}

impl Transform {
    /// Fit the layout bounds `min..max` into a viewport of `viewport` px centred at `origin`,
    /// resetting zoom and pan.
    fn fitted(min: Vec2, max: Vec2, viewport: Vec2, origin: Vec2) -> Self {
        let extent = |lo: f32, hi: f32| (hi - lo).max(MIN_FIT_EXTENT);
        let room = |length: f32| (length - 2.0 * FIT_MARGIN).max(1.0);
        let scale = (room(viewport.x) / extent(min.x, max.x))
            .min(room(viewport.y) / extent(min.y, max.y))
            .min(MAX_FIT_SCALE);
        Self {
            centre: (min + max) * 0.5,
            scale,
            zoom: 1.0,
            pan: Vec2::ZERO,
            origin,
            viewport,
        }
    }

    fn pixels_per_unit(self) -> f32 {
        self.zoom * self.scale
    }

    fn to_screen(self, world: Vec2) -> Vec2 {
        (world - self.centre) * self.pixels_per_unit() + self.origin + self.pan
    }

    fn to_world(self, screen: Vec2) -> Vec2 {
        (screen - self.origin - self.pan) * (1.0 / self.pixels_per_unit()) + self.centre
    }

    /// Zoom by `factor` (clamped to the zoom range) keeping the world point under `cursor` fixed.
    fn zoomed_about(&self, cursor: Vec2, factor: f32) -> Self {
        let world = self.to_world(cursor);
        let zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let pan = cursor - self.origin - (world - self.centre) * (zoom * self.scale);
        Self { zoom, pan, ..*self }
    }

    /// Whether the viewport has an area (it is empty before the first layout and can collapse
    /// while columns are rearranged).
    fn has_viewport(self) -> bool {
        self.viewport.x > 0.0 && self.viewport.y > 0.0
    }

    /// Pan back just enough that the layout bounds `min..max` overlap the viewport by
    /// [`FIT_MARGIN`] px on both axes (by half the viewport when it is smaller), so no pan or
    /// zoom can move the whole graph out of sight.
    fn clamped(self, min: Vec2, max: Vec2) -> Self {
        if !self.has_viewport() {
            return self;
        }
        let (lo, hi) = (self.to_screen(min), self.to_screen(max));
        let shift = |lo: f32, hi: f32, origin: f32, length: f32| {
            let keep = FIT_MARGIN.min(length * 0.5);
            let (start, end) = (origin - length * 0.5 + keep, origin + length * 0.5 - keep);
            if hi < start {
                start - hi
            } else if lo > end {
                end - lo
            } else {
                0.0
            }
        };
        let pan = self.pan
            + Vec2::new(
                shift(lo.x, hi.x, self.origin.x, self.viewport.x),
                shift(lo.y, hi.y, self.origin.y, self.viewport.y),
            );
        Self { pan, ..self }
    }

    /// `screen` moved into the viewport (unchanged while it has no area).
    fn inside_viewport(self, screen: Vec2) -> Vec2 {
        if !self.has_viewport() {
            return screen;
        }
        let half = self.viewport * 0.5;
        let (lo, hi) = (self.origin - half, self.origin + half);
        Vec2::new(screen.x.clamp(lo.x, hi.x), screen.y.clamp(lo.y, hi.y))
    }
}

/// A primary-button press on the canvas.
#[derive(Clone, Copy)]
struct Press {
    /// The node pressed, or `None` for empty space (pans).
    node: Option<usize>,
    start: Vec2,
    last: Vec2,
    /// Moved at least [`CLICK_SLOP`] px since the press.
    dragging: bool,
}

/// How a node is filled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NodeTone {
    /// The hovered node (accent colour).
    Hovered,
    Normal,
    /// Outside the hovered node's neighbourhood ([`DIM_ALPHA`]).
    Dimmed,
}

/// How a label is coloured.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LabelTone {
    /// Outside the hovered node's neighbourhood ([`DIM_ALPHA`]).
    Dimmed,
    /// Muted text.
    Normal,
    /// Foreground text: the active node and the hovered neighbourhood.
    Strong,
}

/// The pointer shape over the canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GraphCursor {
    Arrow,
    /// Over a node (a click activates it).
    PointingHand,
    /// Dragging a node or the view.
    ClosedHand,
}

/// Projected node metadata. The host supplies titles, icons and the meaning of activation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodeStyle {
    pub centre: Vec2,
    pub radius: f32,
    pub tone: NodeTone,
    pub active: bool,
    /// Direct neighbour of the active node, when emphasis was requested.
    pub related: bool,
    /// No label at low zoom in a dense graph, except active and hover-related nodes.
    pub label: Option<LabelTone>,
}

/// Everything the painter draws this frame, in its coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GraphScene<N> {
    /// Edges drawn [`EDGE_WIDTH`] wide in the edge colour.
    pub edges: Vec<(Vec2, Vec2)>,
    /// Edges at the hovered node, drawn [`HOT_EDGE_WIDTH`] wide in the accent colour.
    pub hot_edges: Vec<(Vec2, Vec2)>,
    /// `edges` are dimmed ([`DIM_ALPHA`]) while a node is hovered.
    pub edges_dimmed: bool,
    /// The members of `edges` at the active node, which a painter may draw again on top to
    /// emphasise the centre's links (edges at the hovered node are in `hot_edges` instead).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub centre_edges: Vec<(Vec2, Vec2)>,
    /// Painted after the edges, in order.
    pub nodes: Vec<N>,
    pub cursor: GraphCursor,
}

/// Persistent graph, camera and interaction state. All input coordinates must be in the
/// same pixel space as [`Self::set_viewport`]. No clock or window is required.
pub struct GraphState<K> {
    layout: Option<ForceLayout<K>>,
    transform: Transform,
    /// Refit the view to the layout every frame (first show, mode / centre change, "Fit") until
    /// the user pans, zooms or drags.
    auto_fit: bool,
    /// The layout is still moving; frames keep stepping it.
    animating: bool,
    hovered: Option<usize>,
    press: Option<Press>,
}

impl<K> Default for GraphState<K> {
    fn default() -> Self {
        Self {
            layout: None,
            transform: Transform::default(),
            auto_fit: true,
            animating: false,
            hovered: None,
            press: None,
        }
    }
}

impl<K: Ord + Hash + Clone> GraphState<K> {
    pub fn new(graph: Graph<K>) -> Self {
        Self {
            layout: Some(ForceLayout::new(graph)),
            animating: true,
            ..Self::default()
        }
    }

    /// No graph is present until the first [`Self::retarget`] on a default state.
    pub fn graph(&self) -> Option<&Graph<K>> {
        self.layout.as_ref().map(ForceLayout::graph)
    }

    pub fn layout(&self) -> Option<&ForceLayout<K>> {
        self.layout.as_ref()
    }

    pub fn viewport(&self) -> Vec2 {
        self.transform.viewport
    }

    pub fn zoom(&self) -> f32 {
        self.transform.zoom
    }

    pub fn is_auto_fit(&self) -> bool {
        self.auto_fit
    }

    pub fn is_animating(&self) -> bool {
        self.animating
    }

    /// Keep the positions, hover and drag of surviving keys, even if their indices change.
    /// Dropping the pressed key cancels its gesture rather than activating another key.
    pub fn retarget(&mut self, graph: Graph<K>) {
        if let Some(layout) = &mut self.layout {
            let remap = |index: usize| graph.index_of(&layout.graph().nodes[index].id);
            self.hovered = self.hovered.and_then(remap);
            if let Some(press) = &mut self.press
                && let Some(node) = press.node
            {
                if let Some(index) = remap(node) {
                    press.node = Some(index);
                } else {
                    self.press = None;
                }
            }
            self.animating |= layout.retarget(graph);
        } else {
            self.layout = Some(ForceLayout::new(graph));
            self.animating = true;
        }
    }

    /// Update the painter's coordinates without advancing the simulation.
    pub fn set_viewport(&mut self, origin: Vec2, viewport: Vec2) {
        self.transform.origin = origin;
        self.transform.viewport = viewport;
        if self.auto_fit {
            self.refit();
        } else {
            self.keep_in_view();
        }
    }

    /// Advance at most `steps` simulation steps. Returns true once settled.
    /// A settled layout (or a zero budget) is left untouched.
    pub fn advance_steps(&mut self, steps: usize) -> bool {
        let Some(layout) = &mut self.layout else {
            return true;
        };
        if !self.animating || steps == 0 {
            return !self.animating;
        }
        for _ in 0..steps {
            self.animating = layout.step();
            if !self.animating {
                break;
            }
        }
        if self.auto_fit {
            self.refit();
        } else {
            self.keep_in_view();
        }
        !self.animating
    }

    /// Fit the layout into the viewport, dropping the user's zoom and pan.
    fn refit(&mut self) {
        let (min, max) = self
            .layout
            .as_ref()
            .map_or((Vec2::ZERO, Vec2::ZERO), |b| b.bounds());
        self.transform =
            Transform::fitted(min, max, self.transform.viewport, self.transform.origin);
    }

    /// Undo just enough of the user's pan that the layout stays in view.
    fn keep_in_view(&mut self) {
        if let Some(layout) = &self.layout {
            let (min, max) = layout.bounds();
            self.transform = self.transform.clamped(min, max);
        }
    }

    /// Release any drag and clear hover without changing the camera.
    pub fn cancel_pointer(&mut self) {
        if let Some(press) = self.press.take() {
            self.release_drag(press);
        }
        self.hovered = None;
    }

    /// Refit on the next viewport update without cancelling a surviving gesture.
    pub fn request_fit(&mut self) {
        self.auto_fit = true;
    }

    /// Drop any gesture, zoom and pan; refit until the next manual camera change.
    pub fn fit(&mut self) {
        self.cancel_pointer();
        self.auto_fit = true;
        self.refit();
    }

    /// The node under `screen`, the nearest one when several overlap.
    fn node_at(&self, screen: Vec2) -> Option<usize> {
        let layout = self.layout.as_ref()?;
        layout
            .positions()
            .iter()
            .zip(&layout.graph().nodes)
            .enumerate()
            .filter_map(|(index, (&world, node))| {
                let distance = (self.transform.to_screen(world) - screen).length();
                (distance <= node_radius(node.degree) + HIT_SLOP).then_some((index, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index)
    }

    /// Whether a press on the canvas is in progress (its release belongs to the canvas).
    pub fn is_pressed(&self) -> bool {
        self.press.is_some()
    }

    /// The primary button went down on the canvas at `position`.
    pub fn mouse_down(&mut self, position: Vec2) {
        self.press = Some(Press {
            node: self.node_at(position),
            start: position,
            last: position,
            dragging: false,
        });
    }

    /// Pointer moved; `over` is whether it is over the canvas (or the canvas holds the pointer),
    /// `held` whether the primary button is down. Returns whether anything visible changed.
    pub fn mouse_move(&mut self, position: Vec2, over: bool, held: bool) -> bool {
        let Some(mut press) = self.press else {
            let hovered = if over { self.node_at(position) } else { None };
            let changed = hovered != self.hovered;
            self.hovered = hovered;
            return changed;
        };
        if !held {
            // The release happened where the canvas did not see it.
            self.release_drag(press);
            self.press = None;
            return true;
        }
        if !press.dragging && is_click(press.start, position) {
            return false;
        }
        press.dragging = true;
        self.auto_fit = false;
        match press.node {
            Some(node) => {
                // Kept inside the canvas, so a dragged node cannot be lost either.
                let at = self
                    .transform
                    .to_world(self.transform.inside_viewport(position));
                if let Some(layout) = &mut self.layout {
                    layout.pin(node, at);
                    layout.reheat();
                    self.animating = true;
                }
            }
            None => {
                self.transform.pan += position - press.last;
                self.keep_in_view();
            }
        }
        press.last = position;
        self.press = Some(press);
        true
    }

    /// Ends a press; returns the key to activate when it was a click on a node.
    pub fn mouse_up(&mut self, position: Vec2) -> Option<K> {
        let press = self.press.take()?;
        if !press.dragging && is_click(press.start, position) {
            let layout = self.layout.as_ref()?;
            return press
                .node
                .and_then(|node| layout.graph().nodes.get(node))
                .map(|node| node.id.clone());
        }
        self.release_drag(press);
        self.hovered = self.node_at(position);
        None
    }

    /// The pointer left the canvas without a press: drop the hover. Returns whether it changed.
    pub fn mouse_leave(&mut self) -> bool {
        if self.press.is_some() {
            return false;
        }
        self.hovered.take().is_some()
    }

    /// Let a dragged node go back into the simulation.
    fn release_drag(&mut self, press: Press) {
        if let (Some(node), true, Some(layout)) = (press.node, press.dragging, &mut self.layout) {
            layout.unpin(node);
            layout.reheat();
            self.animating = true;
        }
    }

    /// Wheel at `cursor`: zoom about it by `lines` notches (positive zooms in).
    pub fn scroll(&mut self, cursor: Vec2, lines: f32) {
        self.auto_fit = false;
        self.transform = self.transform.zoomed_about(cursor, ZOOM_STEP.powf(lines));
        self.keep_in_view();
    }

    /// Build the painter's *final* node type in one pass. Keys are borrowed from the
    /// persistent graph, so a serializing frontend can return borrowed IDs and labels.
    /// With `emphasize`, mark direct neighbours and return a separate active-edge layer.
    pub fn scene<'a, N>(
        &'a self,
        active: Option<&K>,
        emphasize: bool,
        mut project: impl FnMut(&'a K, NodeStyle) -> N,
    ) -> Option<GraphScene<N>> {
        let layout = self.layout.as_ref()?;
        let graph = layout.graph();
        let positions = layout.positions();
        let screen = |i: usize| self.transform.to_screen(positions[i]);
        let active = active.and_then(|id| graph.index_of(id));
        let centre = active.filter(|_| emphasize);
        let hovered = self.hovered;
        let label_all = graph.nodes.len() <= LABEL_ALL_NODES || self.transform.zoom >= LABEL_ZOOM;
        let degree = |i: Option<usize>| i.map_or(0, |i| graph.nodes[i].degree);
        let hot = degree(hovered);
        let mut edges = Vec::with_capacity(graph.edges.len() - hot);
        let mut hot_edges = Vec::with_capacity(hot);
        let mut centre_edges =
            Vec::with_capacity(if centre == hovered { 0 } else { degree(centre) });
        // One byte per node only when a neighbourhood is highlighted. Determine both
        // neighbourhoods while traversing the edges, without building adjacency lists.
        const LIT: u8 = 1;
        const RELATED: u8 = 2;
        let mut highlights = if hovered.is_some() || centre.is_some() {
            vec![0u8; graph.nodes.len()]
        } else {
            Vec::new()
        };
        for &(a, b) in &graph.edges {
            let segment = (screen(a), screen(b));
            let hot = hovered == Some(a) || hovered == Some(b);
            if centre == Some(a) || centre == Some(b) {
                highlights[if centre == Some(a) { b } else { a }] |= RELATED;
                if !hot {
                    centre_edges.push(segment);
                }
            }
            if hot {
                highlights[if hovered == Some(a) { b } else { a }] |= LIT;
                hot_edges.push(segment);
            } else {
                edges.push(segment);
            }
        }
        let nodes = graph
            .nodes
            .iter()
            .enumerate()
            .map(|(index, node)| {
                let flags = highlights.get(index).copied().unwrap_or(0);
                let active = Some(index) == active;
                let hovered_node = Some(index) == hovered;
                let lit = hovered_node || flags & LIT != 0;
                let dimmed = hovered.is_some() && !lit;
                let tone = if hovered_node {
                    NodeTone::Hovered
                } else if dimmed {
                    NodeTone::Dimmed
                } else {
                    NodeTone::Normal
                };
                let label = (label_all || lit || active).then_some(if dimmed {
                    LabelTone::Dimmed
                } else if lit || active {
                    LabelTone::Strong
                } else {
                    LabelTone::Normal
                });
                project(
                    &node.id,
                    NodeStyle {
                        centre: screen(index),
                        radius: node_radius(node.degree),
                        tone,
                        active,
                        related: flags & RELATED != 0,
                        label,
                    },
                )
            })
            .collect();
        Some(GraphScene {
            edges,
            hot_edges,
            edges_dimmed: hovered.is_some(),
            centre_edges,
            nodes,
            cursor: match (self.press, self.hovered) {
                (Some(press), _) if press.dragging => GraphCursor::ClosedHand,
                (_, Some(_)) => GraphCursor::PointingHand,
                _ => GraphCursor::Arrow,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f32, y: f32) -> Vec2 {
        Vec2::new(x, y)
    }

    fn close(a: Vec2, b: Vec2) -> bool {
        (a - b).length() < 1e-3
    }

    fn sample() -> Transform {
        Transform {
            centre: v(10.0, -20.0),
            scale: 1.5,
            zoom: 2.0,
            pan: v(30.0, -7.0),
            origin: v(400.0, 300.0),
            viewport: v(800.0, 600.0),
        }
    }

    #[test]
    fn world_and_screen_round_trip() {
        let t = sample();
        for world in [v(0.0, 0.0), v(10.0, -20.0), v(-123.5, 87.25), v(1e3, -1e3)] {
            assert!(close(t.to_world(t.to_screen(world)), world));
        }
        for screen in [v(0.0, 0.0), v(400.0, 300.0), v(812.0, 17.5)] {
            assert!(close(t.to_screen(t.to_world(screen)), screen));
        }
    }

    #[test]
    fn the_centre_is_drawn_at_the_viewport_centre_plus_pan() {
        let t = sample();
        assert!(close(t.to_screen(t.centre), t.origin + t.pan));
        // One unit to the right is zoom * scale pixels to the right.
        assert!(close(
            t.to_screen(t.centre + v(1.0, 0.0)) - t.to_screen(t.centre),
            v(3.0, 0.0)
        ));
    }

    #[test]
    fn zooming_keeps_the_world_point_under_the_cursor() {
        let t = sample();
        let cursor = v(523.0, 141.0);
        let under = t.to_world(cursor);
        for factor in [1.15, 0.5, 1.0 / 1.15, 1.7] {
            let zoomed = t.zoomed_about(cursor, factor);
            assert!(close(zoomed.to_world(cursor), under), "factor {factor}");
            assert!((zoomed.zoom - t.zoom * factor).abs() < 1e-4);
        }
    }

    #[test]
    fn zoom_is_clamped_and_still_keeps_the_cursor_point() {
        let t = sample();
        let cursor = v(100.0, 500.0);
        let under = t.to_world(cursor);
        let max = t.zoomed_about(cursor, 1e6);
        assert_eq!(max.zoom, MAX_ZOOM);
        assert!(close(max.to_world(cursor), under));
        let min = t.zoomed_about(cursor, 1e-6);
        assert_eq!(min.zoom, MIN_ZOOM);
        assert!(close(min.to_world(cursor), under));
    }

    #[test]
    fn fitting_shows_the_whole_layout_inside_the_margins() {
        let (min, max) = (v(-300.0, -100.0), v(500.0, 300.0));
        let t = Transform::fitted(min, max, v(880.0, 600.0), v(440.0, 300.0));
        assert_eq!((t.zoom, t.pan), (1.0, Vec2::ZERO));
        // Width is the tighter side: 800 units into 800 px.
        assert!((t.scale - 1.0).abs() < 1e-5);
        for corner in [min, max, v(min.x, max.y), v(max.x, min.y)] {
            let p = t.to_screen(corner);
            assert!((40.0 - 1e-3..=840.0 + 1e-3).contains(&p.x), "{p:?}");
            assert!((40.0 - 1e-3..=560.0 + 1e-3).contains(&p.y), "{p:?}");
        }
        assert!(close(t.to_screen(v(100.0, 100.0)), v(440.0, 300.0)));
    }

    #[test]
    fn fitting_a_single_node_does_not_blow_it_up() {
        let t = Transform::fitted(v(5.0, 5.0), v(5.0, 5.0), v(2000.0, 2000.0), v(0.0, 0.0));
        assert!(t.scale.is_finite() && t.scale > 0.0 && t.scale <= 2.0);
        assert!(close(t.to_screen(v(5.0, 5.0)), v(0.0, 0.0)));
        // A degenerate viewport still gives a usable transform.
        let tiny = Transform::fitted(v(0.0, 0.0), v(10.0, 10.0), v(0.0, 0.0), v(0.0, 0.0));
        assert!(tiny.scale.is_finite() && tiny.scale > 0.0);
    }

    #[test]
    fn small_movements_are_clicks_larger_ones_drags() {
        let down = v(100.0, 100.0);
        assert!(is_click(down, down));
        assert!(is_click(down, v(102.0, 103.0 - 0.5)));
        assert!(!is_click(down, v(100.0 + CLICK_SLOP, 100.0)));
        assert!(!is_click(down, v(103.0, 103.0)));
    }

    #[test]
    fn nodes_grow_with_their_degree() {
        for degree in 0..64 {
            assert!(
                node_radius(degree + 1) > node_radius(degree),
                "degree {degree}"
            );
        }
    }

    type Network = GraphState<&'static str>;

    fn network(extra: &[&'static str]) -> Graph<&'static str> {
        Graph::from_edges(
            ["hub", "api", "cli", "db", "cache"]
                .into_iter()
                .chain(extra.iter().copied()),
            [
                ("hub", "api"),
                ("hub", "cli"),
                ("hub", "db"),
                ("cache", "db"),
            ],
        )
    }

    /// The small Graph panel canvas at the bottom of the desktop's right column: its top-left
    /// corner and size (window px).
    const CANVAS_ORIGIN: Vec2 = Vec2::new(1140.0, 709.0);
    const CANVAS_SIZE: Vec2 = Vec2::new(296.0, 166.0);

    fn canvas_centre() -> Vec2 {
        CANVAS_ORIGIN + CANVAS_SIZE * 0.5
    }

    /// One animation frame on [`CANVAS_ORIGIN`]..+[`CANVAS_SIZE`], stepping without a budget.
    fn advance(view: &mut Network) -> bool {
        view.set_viewport(canvas_centre(), CANVAS_SIZE);
        !view.advance_steps(usize::MAX)
    }

    /// A panel showing `graph`, settled and fitted into the canvas.
    fn shown(graph: Graph<&'static str>) -> Network {
        let mut view = Network::default();
        view.retarget(graph);
        while advance(&mut view) {}
        view
    }

    /// Whether the layout's bounding box is drawn at least partly inside the canvas.
    fn layout_on_screen(view: &Network) -> bool {
        let (min, max) = view.layout().unwrap().bounds();
        let (lo, hi) = (view.transform.to_screen(min), view.transform.to_screen(max));
        let (start, end) = (CANVAS_ORIGIN, CANVAS_ORIGIN + CANVAS_SIZE);
        hi.x >= start.x && lo.x <= end.x && hi.y >= start.y && lo.y <= end.y
    }

    fn is_pinned(view: &Network, node: usize) -> bool {
        view.layout().unwrap().is_pinned(node)
    }

    fn index(view: &Network, name: &'static str) -> usize {
        view.graph().unwrap().index_of(&name).unwrap()
    }

    fn screen_of(view: &Network, node: usize) -> Vec2 {
        view.transform
            .to_screen(view.layout().unwrap().positions()[node])
    }

    /// Press at `down`, move to `up` in twelve steps (like the uinput drag) and release.
    fn drag(view: &mut Network, down: Vec2, up: Vec2) {
        view.mouse_down(down);
        for i in 1..=12 {
            view.mouse_move(down + (up - down) * (i as f32 / 12.0), true, true);
        }
        view.mouse_up(up);
        advance(view);
    }

    #[test]
    fn panning_or_zooming_never_moves_the_graph_out_of_the_canvas() {
        // Bug A: a press on the empty canvas dragged far outside it (into the editor column) used
        // to pan the whole graph out of sight, and the pan survived re-toggling the panel.
        let corner = v(1145.0, 714.0);
        for up in [
            v(1000.0, 400.0),
            v(5000.0, 5000.0),
            v(-4000.0, 800.0),
            v(1200.0, -9000.0),
        ] {
            let mut view = shown(network(&[]));
            assert!(layout_on_screen(&view));
            assert_eq!(view.node_at(corner), None);
            drag(&mut view, corner, up);
            assert!(layout_on_screen(&view), "dragged to {up:?}");
            assert!(!view.auto_fit && view.press.is_none());

            for lines in [40.0, -40.0] {
                let mut view = shown(network(&[]));
                view.scroll(corner, lines);
                drag(&mut view, corner, up);
                assert!(layout_on_screen(&view), "zoom {lines}, dragged to {up:?}");
            }
        }
        // A collapsed viewport (columns being rearranged) leaves the pan alone.
        let collapsed = Transform {
            viewport: Vec2::ZERO,
            ..sample()
        };
        assert_eq!(collapsed.clamped(v(1e4, 1e4), v(2e4, 2e4)), collapsed);
    }

    #[test]
    fn a_dragged_node_stays_inside_the_canvas() {
        let mut view = shown(network(&["isolated"]));
        let lonely = index(&view, "isolated");
        let at = screen_of(&view, lonely);
        view.mouse_down(at);
        assert_eq!(view.press.and_then(|press| press.node), Some(lonely));
        view.mouse_move(v(-3000.0, 9000.0), true, true);
        assert!(is_pinned(&view, lonely));
        // Held at the canvas corner nearest to the pointer (bottom left).
        assert!(close(
            screen_of(&view, lonely),
            CANVAS_ORIGIN + v(0.0, CANVAS_SIZE.y)
        ));
    }

    #[test]
    fn fit_drops_zoom_pan_hover_and_the_press() {
        let mut view = shown(network(&[]));
        let hub = index(&view, "hub");
        let at = screen_of(&view, hub);
        view.mouse_down(at);
        view.mouse_move(at + v(30.0, 20.0), true, true);
        assert!(is_pinned(&view, hub));
        view.scroll(at, 5.0);
        view.hovered = Some(hub);

        view.fit();
        assert!(view.press.is_none() && view.hovered.is_none() && view.auto_fit);
        assert!(!is_pinned(&view, hub));
        assert_eq!((view.transform.zoom, view.transform.pan), (1.0, Vec2::ZERO));
        while advance(&mut view) {}
        let (min, max) = view.layout().unwrap().bounds();
        assert_eq!(
            view.transform,
            Transform::fitted(min, max, CANVAS_SIZE, canvas_centre())
        );
        assert!(layout_on_screen(&view));
    }

    #[test]
    fn a_rebuild_mid_drag_keeps_the_press_and_hover_on_their_keys() {
        let mut view = shown(network(&[]));
        let hub = index(&view, "hub");
        let at = screen_of(&view, hub);
        view.mouse_down(at);
        view.mouse_move(at + v(30.0, 20.0), true, true);
        view.hovered = Some(hub);

        // A new key sorting first shifts every index.
        view.retarget(network(&["0 New"]));
        let moved = index(&view, "hub");
        assert_ne!(moved, hub);
        assert_eq!(view.press.and_then(|press| press.node), Some(moved));
        assert_eq!(view.hovered, Some(moved));
        assert!(is_pinned(&view, moved));
        view.mouse_up(at + v(30.0, 20.0));
        assert!(!is_pinned(&view, moved));

        // The pressed node itself disappearing ends the press.
        let mut view = shown(network(&["isolated"]));
        let lonely = index(&view, "isolated");
        view.mouse_down(screen_of(&view, lonely));
        view.hovered = Some(lonely);
        view.retarget(network(&[]));
        assert!(view.press.is_none() && view.hovered.is_none());
    }

    #[test]
    fn a_click_on_a_node_activates_it_and_a_drag_does_not() {
        let mut view = shown(network(&[]));
        let hub = index(&view, "hub");
        let at = screen_of(&view, hub);
        view.mouse_down(at);
        assert!(view.is_pressed());
        assert_eq!(view.mouse_up(at + v(1.0, 1.0)), Some("hub"));
        assert!(!view.is_pressed());

        view.mouse_down(at);
        view.mouse_move(at + v(30.0, 0.0), true, true);
        assert_eq!(view.mouse_up(at + v(30.0, 0.0)), None);
        // Empty space activates nothing.
        let corner = CANVAS_ORIGIN + v(2.0, 2.0);
        view.mouse_down(corner);
        assert_eq!(view.mouse_up(corner), None);
    }

    #[test]
    fn the_layout_settles_so_frames_stop() {
        // One step per frame: the budget is spent after the first step.
        let frame = |view: &mut Network| {
            view.set_viewport(canvas_centre(), CANVAS_SIZE);
            view.advance_steps(1)
        };
        let mut view = Network::default();
        assert!(frame(&mut view), "nothing shown, nothing to animate");
        view.retarget(network(&[]));
        let mut frames = 1;
        while !frame(&mut view) {
            frames += 1;
            assert!(frames < 10_000, "the layout never settled");
        }
        assert!(frames > 1, "a fresh layout takes several frames");
        // Settled and unchanged: no further frames until something moves it.
        assert!(frame(&mut view));
        view.retarget(network(&[]));
        assert!(
            frame(&mut view),
            "an identical graph keeps the settled layout"
        );
        view.retarget(network(&["New"]));
        assert!(!frame(&mut view), "a changed graph animates again");
        // An unlimited budget settles within one frame.
        assert!(!advance(&mut view));
    }

    #[test]
    fn missing_and_duplicate_endpoints_do_not_distort_hover_or_activation() {
        let graph = Graph::from_edges([10, 20, 20, 30], [(10, 20), (20, 10), (30, 30), (20, 40)]);
        let mut view = GraphState::new(graph);
        view.set_viewport(canvas_centre(), CANVAS_SIZE);
        view.advance_steps(usize::MAX);
        let at = view
            .scene(None, false, |_, node| node.centre)
            .unwrap()
            .nodes[1];
        assert!(view.mouse_move(at, true, false));
        let scene = view.scene(Some(&10), true, |_, node| node).unwrap();
        assert_eq!(scene.hot_edges.len(), 1);
        assert!(scene.edges.is_empty() && scene.centre_edges.is_empty());
        assert!(scene.nodes[1].related);
        assert_eq!(scene.nodes[2].tone, NodeTone::Dimmed);
        view.mouse_down(at);
        view.retarget(Graph::from_edges([5, 10, 20, 30], [(10, 20)]));
        assert_eq!(view.mouse_up(at), Some(20));
    }
}
