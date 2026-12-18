//! Studio's committed curves, in world units. The canvas asks the same router for
//! painting, picking and transfers; it still owns all three operations.
use std::collections::{HashMap, HashSet};

use gc_flow::{
    Connection, Edge, EdgeId, EdgePath, EdgeRouter, FlowState, NodeId, NodeShape, Rect, Revision,
    Route, Segment, Segments, Vec2,
};
use smallvec::{SmallVec, smallvec};

use super::Document;

#[derive(Default)]
pub(super) struct Routes {
    revision: Option<Revision>,
    preview: bool,
    paths: HashMap<EdgeId, Planned>,
}

struct Planned(EdgePath);

impl EdgeRouter for Planned {
    fn route(&self, source: Vec2, target: Vec2) -> EdgePath {
        if self.0.start == source && self.0.point_at(1.) == target {
            self.0.clone()
        } else {
            Route::Bezier.route(source, target)
        }
    }
}

impl Routes {
    pub(super) fn router<'a>(
        &'a self,
        edge: Option<&Edge<()>>,
        fallback: &'a Route,
    ) -> &'a dyn EdgeRouter {
        if *fallback == Route::Bezier
            && !self.preview
            && let Some(path) = edge.and_then(|e| self.paths.get(&e.id))
        {
            return path;
        }
        fallback
    }

    pub(super) fn prepare(&mut self, flow: &Document, state: &FlowState, route: Route) {
        self.preview = state.geometry_preview();
        if self.preview || route != Route::Bezier || self.revision == Some(flow.revision()) {
            return;
        }
        self.revision = Some(flow.revision());
        self.paths.clear();
        if flow.edges().is_empty() {
            return;
        }
        let cards: Vec<_> = flow
            .nodes()
            .iter()
            .filter(|n| n.shape == NodeShape::Card)
            .map(|n| {
                let min = state.position(flow, n);
                (
                    n.id,
                    Rect {
                        min,
                        max: min + state.size(flow, n),
                    },
                )
            })
            .collect();

        // Order neighbouring destinations of one socket geometrically, independent of
        // insertion order. Keep the total spread bounded even for a large fan-out.
        let anchor = |ep| {
            state
                .world_anchor(flow, ep)
                .expect("validated edge endpoint")
        };
        let mut edges: Vec<_> = flow
            .edges()
            .iter()
            .map(|e| (e, anchor(e.connection.target)))
            .collect();
        let source_key = |c: Connection| (c.source.node.0, c.source.key);
        edges.sort_unstable_by(|(a, p), (b, q)| {
            source_key(a.connection)
                .cmp(&source_key(b.connection))
                .then_with(|| p.y.total_cmp(&q.y))
                .then_with(|| p.x.total_cmp(&q.x))
                .then_with(|| a.id.0.cmp(&b.id.0))
        });
        let mut occupied = HashSet::new();
        for bundle in edges.chunk_by(|(a, p), (b, q)| {
            a.connection.source == b.connection.source && (*p - *q).length() < 48.
        }) {
            let start = anchor(bundle[0].0.connection.source);
            let count = bundle.len() as f32;
            for (i, &(edge, end)) in bundle.iter().enumerate() {
                let span = end - start;
                let lane = 18. * (2. * i as f32 + 1. - count) / count;
                let bias = Vec2::new(-span.y, span.x) * (lane / span.length().max(80.));
                let planner = Planner {
                    cards: &cards,
                    connection: edge.connection,
                };
                if let Some(path) = planner.plan(start, end, bias, &mut occupied) {
                    self.paths.insert(edge.id, Planned(path));
                }
            }
        }
    }
}

struct Planner<'a> {
    cards: &'a [(NodeId, Rect)],
    connection: Connection,
}

// At most five added knots, two alternatives per obstruction. A hopelessly
// crowded corridor keeps the ordinary curve rather than touring the diagram.
const MAX_KNOTS: usize = 7;
type Knots = SmallVec<[Vec2; MAX_KNOTS]>;

// Only reserve interior turns. Curves are expected to meet at shared sockets.
fn turns(path: &EdgePath) -> impl Iterator<Item = Vec2> + '_ {
    path.segments[..path.segments.len() - 1]
        .iter()
        .map(|segment| {
            let Segment::Cubic(_, _, p) = *segment else {
                unreachable!()
            };
            p
        })
}

fn cell(p: Vec2) -> (i32, i32) {
    ((p.x / 10.).round() as i32, (p.y / 10.).round() as i32)
}

impl Planner<'_> {
    fn plan(
        &self,
        start: Vec2,
        end: Vec2,
        bias: Vec2,
        occupied: &mut HashSet<(i32, i32)>,
    ) -> Option<EdgePath> {
        let limit = (end - start).length() * 1.4 + 64.;
        let (_, mut path) = self.clear_path(&mut smallvec![start, end], limit)?;
        // Spread *after* choosing the corridor so siblings don't swap sides of
        // an obstacle just because one of their lanes makes a shorter detour.
        if bias != Vec2::ZERO {
            let mut knots: Knots = smallvec![start];
            if path.segments.len() == 1 {
                knots.push(Rect::new(start, end).center() + bias);
            } else {
                knots.extend(turns(&path).map(|p| p + bias));
            }
            knots.push(end);
            let spread = spline(&knots);
            if self.obstruction(&spread).is_none() {
                path = spread;
            }
        }
        if path.segments.len() == 1 {
            return None;
        }
        // Independent sources can converge on the same obstacle corner. Try a
        // parallel lane, retaining the original detour if the corridor is too narrow.
        if turns(&path).any(|p| occupied.contains(&cell(p))) {
            let d = end - start;
            let normal = Vec2::new(-d.y, d.x) * (1. / d.length().max(1.));
            for offset in [14., -14., 28., -28.] {
                let mut points: Knots = smallvec![start];
                points.extend(turns(&path).map(|p| p + normal * offset));
                points.push(end);
                let candidate = spline(&points);
                if turns(&candidate).all(|p| !occupied.contains(&cell(p)))
                    && self.obstruction(&candidate).is_none()
                {
                    path = candidate;
                    break;
                }
            }
        }
        occupied.extend(turns(&path).map(cell));
        path.label = path.point_at(0.5);
        Some(path)
    }

    fn obstruction(&self, path: &EdgePath) -> Option<(usize, Rect)> {
        let mut from = path.start;
        for (index, &segment) in path.segments.iter().enumerate() {
            let Segment::Cubic(a, b, to) = segment else {
                unreachable!()
            };
            for &(id, card) in self.cards {
                if id != self.connection.source.node
                    && id != self.connection.target.node
                    && crosses([from, a, b, to], card, 10)
                {
                    return Some((index, card));
                }
            }
            from = to;
        }
        None
    }

    fn clear_path(&self, points: &mut Knots, mut limit: f32) -> Option<(f32, EdgePath)> {
        let length: f32 = points.windows(2).map(|w| (w[1] - w[0]).length()).sum();
        if length > limit {
            return None;
        }
        let path = spline(points);
        let Some((i, card)) = self.obstruction(&path) else {
            return Some((length, path));
        };
        if points.len() == MAX_KNOTS {
            return None;
        }
        let mut best = None;
        for bend in bends(points[i], points[i + 1], card) {
            points.insert(i + 1, bend);
            if let Some(candidate) = self.clear_path(points, limit) {
                limit = candidate.0;
                best = Some(candidate);
            }
            points.remove(i + 1);
        }
        best
    }
}

// Split only the control hulls that straddle the card, not a fixed set of
// samples that could miss a thin crossing or mistake a clear diagonal for one.
fn crosses([a, b, c, d]: [Vec2; 4], card: Rect, depth: u8) -> bool {
    let bounds = Rect::new(a, d).union(Rect::new(b, c));
    if !card.intersects(bounds) {
        return false;
    }
    if depth == 0 || card.contains(bounds) {
        return true;
    }
    let mid = |a: Vec2, b: Vec2| Vec2::new(a.x.midpoint(b.x), a.y.midpoint(b.y));
    let (ab, bc, cd) = (mid(a, b), mid(b, c), mid(c, d));
    let (left, right) = (mid(ab, bc), mid(bc, cd));
    let center = mid(left, right);
    crosses([a, ab, left, center], card, depth - 1)
        || crosses([center, right, cd, d], card, depth - 1)
}

// In the span's dominant axis try either side of the blocker. Bend at the
// exposed corner, or arch over its middle if both corners need clearing.
fn bends(a: Vec2, b: Vec2, card: Rect) -> impl Iterator<Item = Vec2> {
    const GAP: f32 = 20.;
    let vertical = (b.y - a.y).abs() > (b.x - a.x).abs();
    let axes = move |p: Vec2| if vertical { Vec2::new(p.y, p.x) } else { p };
    let (a, b) = (axes(a), axes(b));
    let (a, b) = if a.x < b.x { (a, b) } else { (b, a) };
    let (lo, hi) = (axes(card.min), axes(card.max));
    [(lo.y, -1.), (hi.y, 1.)]
        .into_iter()
        .filter_map(move |(edge, side)| {
            let enter = (a.y - edge) * side <= 0.;
            let exit = (b.y - edge) * side <= 0.;
            if (enter && a.x >= lo.x) || (exit && b.x <= hi.x) {
                return None;
            }
            let mut y = edge + side * GAP;
            let x = match (enter, exit) {
                (true, true) => {
                    y += side * (0.1 * (hi.x - lo.x)).min(32.);
                    lo.x.midpoint(hi.x)
                }
                (true, false) => (lo.x - GAP).max(a.x.midpoint(lo.x)),
                (false, true) => (hi.x + GAP).min(b.x.midpoint(hi.x)),
                (false, false) => return None,
            };
            Some(axes(Vec2::new(x, y)))
        })
}

// Each internal knot has one shared tangent, trimmed to half of both adjacent
// spans. Flatten a reversing axis at its extremum; leave the ports horizontally.
fn spline(points: &[Vec2]) -> EdgePath {
    let start = points[0];
    if let [_, end] = points {
        return Route::Bezier.route(start, *end);
    }
    let lead = |d: Vec2| {
        Vec2::new(
            if d.x > 0. {
                d.x * 0.5
            } else {
                (d.length() * 0.3).min(64.)
            },
            0.,
        )
    };
    let slope = |a: f32, b: f32| {
        if a.signum() == b.signum() {
            a.signum() * a.abs().min(b.abs()) * 0.5
        } else {
            0.
        }
    };
    let mut tangent = lead(points[1] - start);
    let mut bounds = Rect::new(start, start);
    let mut segments = Segments::new();
    for i in 1..points.len() {
        let (from, to) = (points[i - 1], points[i]);
        let a = from + tangent;
        let d = to - from;
        tangent = if let Some(&next) = points.get(i + 1) {
            let e = next - to;
            Vec2::new(slope(d.x, e.x), slope(d.y, e.y))
        } else {
            lead(d)
        };
        let b = to - tangent;
        segments.push(Segment::Cubic(a, b, to));
        bounds = bounds.union(Rect::new(a, b)).union(Rect::new(from, to));
    }
    EdgePath {
        start,
        segments,
        bounds,
        label: start,
    }
}

#[cfg(test)]
mod tests {
    use super::Routes;
    use crate::{Card, Document};
    use gc_flow::{
        Connection, Edge, EdgeId, EdgePath, EdgeRouter, Endpoint, FlowState, Handle, Node, NodeId,
        NodeShape, Press, Rect, Role, Route, Socket, Vec2,
    };

    fn card(id: u64, x: f32, y: f32) -> Node<Card> {
        let input = Handle {
            socket: Socket(1),
            single: true,
            role: Role::Target,
            key: 0,
            offset: 0.5,
        };
        Node {
            shape: NodeShape::Card,
            collapsed: false,
            id: NodeId(id),
            kind: "Test".into(),
            parent: None,
            min_size: Vec2::new(40., 30.),
            position: Vec2::new(x, y),
            size: Vec2::new(120., 120.),
            handles: vec![
                input,
                Handle {
                    key: 1,
                    offset: 0.55,
                    ..input
                },
                Handle {
                    role: Role::Source,
                    single: false,
                    ..input
                },
            ],
            data: Card {
                inputs: vec!["a", "b"],
                outputs: vec!["out"],
                fields: vec![],
            },
        }
    }

    fn document(blocker: Node<Card>, count: u32) -> Document {
        let edges = (0..count)
            .map(|key| Edge {
                id: EdgeId(u64::from(key)),
                data: (),
                connection: Connection {
                    source: Endpoint {
                        node: NodeId(1),
                        role: Role::Source,
                        key: 0,
                    },
                    target: Endpoint {
                        node: NodeId(2),
                        role: Role::Target,
                        key,
                    },
                },
            })
            .collect();
        Document::try_new(
            vec![card(1, -120., -60.), card(2, 480., -60.), blocker],
            edges,
        )
        .unwrap()
    }

    fn curve(routes: &Routes, flow: &Document, state: &FlowState, index: usize) -> EdgePath {
        let edge = &flow.edges()[index];
        let c = edge.connection;
        routes.router(Some(edge), &Route::Bezier).route(
            state.world_anchor(flow, c.source).unwrap(),
            state.world_anchor(flow, c.target).unwrap(),
        )
    }

    #[test]
    fn transfers_and_picking_use_the_clear_curve_not_the_occluded_chord() {
        let flow = document(card(3, 180., -60.), 1);
        let state = FlowState::default();
        let mut routes = Routes::default();
        routes.prepare(&flow, &state, Route::Bezier);
        let path = curve(&routes, &flow, &state, 0);
        assert_eq!(path.point_at(0.), Vec2::ZERO);
        assert_eq!(path.point_at(1.), Vec2::new(480., 0.));
        assert!(!path.hit_test(Vec2::new(240., 0.), 7.));
        let card = Rect::new(Vec2::new(180., -60.), Vec2::new(300., 60.));
        for i in 0..=64 {
            let p = path.point_at(i as f32 / 64.);
            assert!(!card.contains(Rect::new(p, p)));
            assert!(path.bounds.contains(Rect::new(p, p)));
            assert!(path.hit_test(p, 0.05));
        }
    }

    #[test]
    fn nearby_siblings_are_separately_pickable_but_keep_the_shared_socket() {
        let state = FlowState::default();
        for y in [-200., -60.] {
            let flow = document(card(3, 180., y), 2);
            let mut routes = Routes::default();
            routes.prepare(&flow, &state, Route::Bezier);
            let a = curve(&routes, &flow, &state, 0);
            let b = curve(&routes, &flow, &state, 1);
            assert_eq!(a.start, b.start);
            assert!(!a.hit_test(b.point_at(0.5), 7.));
            assert!(!b.hit_test(a.point_at(0.5), 7.));
            let end = a.point_at(1.);
            assert_eq!(
                routes
                    .router(None, &Route::Bezier)
                    .route(a.start, end)
                    .segments,
                Route::Bezier.route(a.start, end).segments
            );
            for style in [Route::Straight, Route::Step, Route::SmoothStep] {
                assert_eq!(
                    routes
                        .router(flow.edges().first(), &style)
                        .route(a.start, end)
                        .segments,
                    style.route(a.start, end).segments
                );
            }
        }
    }

    #[test]
    fn different_outputs_do_not_merge_at_the_same_detour() {
        let graph = document(card(3, 180., -45.), 2);
        let mut nodes = graph.nodes().to_vec();
        let mut edges = graph.edges().to_vec();
        let output = nodes[0].handles[2];
        nodes[0].handles.push(Handle {
            key: 1,
            offset: 0.55,
            ..output
        });
        edges[1].connection.source.key = 1;
        let flow = Document::try_new(nodes, edges).unwrap();
        let mut routes = Routes::default();
        let state = FlowState::default();
        routes.prepare(&flow, &state, Route::Bezier);
        let a = curve(&routes, &flow, &state, 0);
        let b = curve(&routes, &flow, &state, 1);
        assert!(!a.hit_test(b.point_at(0.5), 7.));
        assert!(!b.hit_test(a.point_at(0.5), 7.));
    }

    #[test]
    fn camera_and_cancel_keep_the_bend_but_preview_and_accepted_move_do_not() {
        let mut flow = document(card(3, 180., -60.), 1);
        let mut state = FlowState::default();
        let mut routes = Routes::default();
        let read = |routes: &mut Routes, flow: &Document, state: &FlowState| {
            routes.prepare(flow, state, Route::Bezier);
            curve(routes, flow, state, 0).segments
        };
        let bent = read(&mut routes, &flow, &state);
        let direct = Route::Bezier
            .route(Vec2::ZERO, Vec2::new(480., 0.))
            .segments;
        assert_ne!(bent, direct);
        state.pan_by(Vec2::new(150., 300.));
        state.zoom_at(Vec2::ZERO, 1.5);
        assert_eq!(read(&mut routes, &flow, &state), bent);
        let drag = Vec2::new(0., 360.);
        state.press(&flow, Press::Resize(NodeId(3)), Vec2::ZERO);
        state.drag(&flow, drag);
        assert_eq!(read(&mut routes, &flow, &state), direct);
        state.cancel();
        assert_eq!(read(&mut routes, &flow, &state), bent);
        state.press(&flow, Press::Header(NodeId(3)), Vec2::ZERO);
        state.drag(&flow, drag);
        assert_eq!(read(&mut routes, &flow, &state), direct);
        let request = state.release(&flow, drag).unwrap();
        flow.apply(request, None).unwrap();
        assert_eq!(read(&mut routes, &flow, &state), direct);
    }
}
