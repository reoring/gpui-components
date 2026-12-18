use std::collections::HashMap;

use crate::{EdgePath, EdgeRouter, Flow, FlowState, NodeShape, Rect, Revision, Route};

/// Accepted world geometry for one document revision and built-in route. A host can
/// reuse it across view changes, but must use live geometry during a move or resize.
#[derive(Debug, Default)]
pub struct Scene {
    key: Option<(Revision, Route)>,
    nodes: Index,
    edges: Index,
    paths: Vec<EdgePath>,
    groups: Vec<usize>,
    #[cfg(feature = "ui")]
    group_ranks: Vec<usize>,
    overview: Vec<Rect>,
}

impl Scene {
    /// Returns true when geometry was rebuilt. Changing just the route keeps the
    /// node index, group order and overview intact.
    pub fn prepare<N, E>(&mut self, flow: &Flow<N, E>, route: Route) -> bool {
        let revision = flow.revision();
        if self.matches(revision, route) {
            return false;
        }
        let state = FlowState::default();
        if self.key.is_none_or(|(old, _)| old != revision) {
            let mut groups = HashMap::new();
            self.nodes
                .rebuild(flow.nodes().iter().enumerate().map(|(i, node)| {
                    if node.shape == NodeShape::Group {
                        groups.insert(node.id, i);
                    }
                    let min = state.position(flow, node);
                    Rect {
                        min,
                        max: min + state.size(flow, node),
                    }
                }));
            self.groups.clear();
            #[cfg(feature = "ui")]
            self.group_ranks.clear();
            if !groups.is_empty() {
                self.groups
                    .extend(flow.parents_first().iter().filter_map(|id| groups.get(id)));
                #[cfg(feature = "ui")]
                {
                    self.group_ranks.resize(flow.nodes().len(), 0);
                    for (rank, &index) in self.groups.iter().enumerate() {
                        self.group_ranks[index] = rank;
                    }
                }
            }
            self.overview = self.bounds().map_or_else(Vec::new, |bounds| {
                overview_bins(
                    flow.nodes().len(),
                    bounds,
                    self.nodes.items.iter().map(|i| i.bounds),
                )
            });
        }
        self.paths.clear();
        self.paths.extend(flow.edges().iter().map(|edge| {
            // Flow validates both endpoints before admitting an edge.
            let c = edge.connection;
            let source = state.world_anchor(flow, c.source).unwrap();
            let target = state.world_anchor(flow, c.target).unwrap();
            route.route(source, target)
        }));
        self.edges.rebuild(self.paths.iter().map(|p| p.bounds));
        self.key = Some((revision, route));
        true
    }

    pub fn matches(&self, revision: Revision, route: Route) -> bool {
        self.key == Some((revision, route))
    }

    /// Document indices of all frames touching the world rectangle, including groups.
    /// Expand the query for any screen-space decorations before calling.
    pub fn nodes(&self, rect: Rect) -> Vec<usize> {
        self.nodes.query(rect)
    }

    /// Document indices of wires whose conservative routed bounds touch the world
    /// rectangle. For picking, test the resulting paths against the pointer as well.
    pub fn edges(&self, rect: Rect) -> Vec<usize> {
        self.edges.query(rect)
    }

    /// The same route used for indexing, by document edge index.
    pub fn path(&self, edge_index: usize) -> &EdgePath {
        &self.paths[edge_index]
    }

    /// Union of every displayed node frame, independent of the viewport.
    pub fn bounds(&self) -> Option<Rect> {
        self.nodes.tree.first().copied()
    }

    /// Document node indices in outermost-first frame paint order.
    pub fn groups(&self) -> &[usize] {
        &self.groups
    }

    /// Order a subset of visible groups without walking all offscreen groups.
    #[cfg(feature = "ui")]
    pub(crate) fn group_rank(&self, node_index: usize) -> usize {
        self.group_ranks[node_index]
    }

    /// Coarse world frames for a large minimap; empty means paint exact node frames.
    pub fn overview(&self) -> &[Rect] {
        &self.overview
    }
}

/// Bin by center, but keep the full extent of every frame assigned to each bin.
/// The live preview and the accepted scene share this same primitive budget.
pub(crate) fn overview_bins(
    node_count: usize,
    bounds: Rect,
    frames: impl Iterator<Item = Rect>,
) -> Vec<Rect> {
    const SIDE: usize = 16;
    if node_count <= SIDE * SIDE {
        return Vec::new();
    }
    let axis = |min: f32, max: f32| {
        // The difference of two finite world coordinates can overflow f32.
        let min = f64::from(min);
        let span = f64::from(max) - min;
        let scale = if span > 0. { SIDE as f64 / span } else { 0. };
        move |v: f32| (((f64::from(v) - min) * scale) as usize).min(SIDE - 1)
    };
    let x = axis(bounds.min.x, bounds.max.x);
    let y = axis(bounds.min.y, bounds.max.y);
    let mut bins: [Option<Rect>; SIDE * SIDE] = [None; SIDE * SIDE];
    for frame in frames {
        let center = frame.center();
        let bin = &mut bins[y(center.y) * SIDE + x(center.x)];
        *bin = Some(bin.map_or(frame, |r| r.union(frame)));
    }
    bins.into_iter().flatten().collect()
}

#[derive(Debug)]
struct Item {
    index: usize,
    bounds: Rect,
}

/// A complete binary bounds tree in heap order. Each split bisects a contiguous
/// slice of items, so traversal needs neither stored child pointers nor a work list.
#[derive(Debug, Default)]
struct Index {
    items: Vec<Item>,
    tree: Vec<Rect>,
}

impl Index {
    fn rebuild(&mut self, bounds: impl Iterator<Item = Rect>) {
        const LEAF_SIZE: usize = 8;
        self.items.clear();
        self.items.extend(
            bounds
                .enumerate()
                .map(|(index, bounds)| Item { index, bounds }),
        );
        let Some(first) = self.items.first() else {
            self.tree.clear();
            return;
        };
        let leaves = self.items.len().div_ceil(LEAF_SIZE).next_power_of_two();
        self.tree.resize(2 * leaves - 1, first.bounds);
        Self::pack(&mut self.tree, 0, &mut self.items);
    }

    fn pack(tree: &mut [Rect], root: usize, items: &mut [Item]) -> Rect {
        let left = 2 * root + 1;
        let bounds = if left >= tree.len() {
            items.iter().map(|i| i.bounds).reduce(Rect::union).unwrap()
        } else {
            // Split on center spread, not wire length: parallel long wires can
            // cover the entire horizontal axis yet be well separated vertically.
            let spread = items
                .iter()
                .map(|i| {
                    let c = i.bounds.center();
                    Rect { min: c, max: c }
                })
                .reduce(Rect::union)
                .unwrap()
                .size();
            let key = |i: &Item| {
                let c = i.bounds.center();
                if spread.x >= spread.y { c.x } else { c.y }
            };
            let mid = items.len() / 2;
            items.select_nth_unstable_by(mid, |a, b| key(a).total_cmp(&key(b)));
            let (a, b) = items.split_at_mut(mid);
            Self::pack(tree, left, a).union(Self::pack(tree, left + 1, b))
        };
        tree[root] = bounds;
        bounds
    }

    fn query(&self, rect: Rect) -> Vec<usize> {
        let Some(&bounds) = self.tree.first() else {
            return Vec::new();
        };
        if rect.contains(bounds) {
            return (0..self.items.len()).collect();
        }
        let mut hits = Vec::new();
        self.visit(0, &self.items, rect, &mut hits);
        hits.sort_unstable();
        hits
    }

    fn visit(&self, root: usize, items: &[Item], rect: Rect, hits: &mut Vec<usize>) {
        let bounds = self.tree[root];
        if !rect.intersects(bounds) {
            return;
        }
        let left = 2 * root + 1;
        if rect.contains(bounds) {
            hits.extend(items.iter().map(|i| i.index));
        } else if left >= self.tree.len() {
            hits.extend(
                items
                    .iter()
                    .filter(|i| rect.intersects(i.bounds))
                    .map(|i| i.index),
            );
        } else {
            let (a, b) = items.split_at(items.len() / 2);
            self.visit(left, a, rect, hits);
            self.visit(left + 1, b, rect, hits);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Connection, Edge, EdgeId, Endpoint, Handle, Node, NodeId, Press, Role, Socket, Vec2,
    };

    const ROUTES: [Route; 4] = [
        Route::Straight,
        Route::Bezier,
        Route::Step,
        Route::SmoothStep,
    ];

    fn card(id: u64, x: f32, y: f32) -> Node<()> {
        let handle = |role| Handle {
            role,
            key: 0,
            offset: 0.5,
            socket: Socket(0),
            single: false,
        };
        Node {
            id: NodeId(id),
            kind: "test".into(),
            shape: NodeShape::Card,
            parent: None,
            collapsed: false,
            position: Vec2::new(x, y),
            size: Vec2::new(100., 80.),
            min_size: Vec2::new(40., 30.),
            handles: vec![handle(Role::Source), handle(Role::Target)],
            data: (),
        }
    }

    fn wire(from: u64, to: u64) -> Edge<()> {
        let port = |node, role| Endpoint {
            node: NodeId(node),
            role,
            key: 0,
        };
        Edge {
            id: EdgeId(from),
            connection: Connection {
                source: port(from, Role::Source),
                target: port(to, Role::Target),
            },
            data: (),
        }
    }

    fn point(x: f32, y: f32) -> Rect {
        let p = Vec2::new(x, y);
        Rect { min: p, max: p }
    }

    #[test]
    fn nested_folded_frames_follow_approved_edits_not_drag_previews() {
        let mut child = card(1, 10., 10.);
        child.collapsed = true;
        child.parent = Some(NodeId(2));
        let mut inner = card(2, 50., 50.);
        inner.shape = NodeShape::Group;
        inner.handles.clear();
        inner.parent = Some(NodeId(3));
        inner.size = Vec2::new(200., 180.);
        let mut outer = card(3, -300., -100.);
        outer.shape = NodeShape::Group;
        outer.handles.clear();
        outer.size = Vec2::new(360., 270.);
        let mut flow = Flow::try_new(
            vec![child, inner, card(4, 500., 40.), outer],
            vec![wire(1, 4)],
        )
        .unwrap();
        let mut view = FlowState::default();
        let grab = view.screen(Vec2::new(-280., -85.));
        let drop = view.screen(Vec2::new(-280., 915.));
        view.press(&flow, Press::Header(NodeId(3)), grab);
        view.drag(&flow, drop);
        assert!(view.geometry_preview());
        let mut scene = Scene::default();
        let route = Route::Bezier;
        assert!(scene.prepare(&flow, route));
        assert_eq!(scene.groups(), &[3, 1]);
        #[cfg(feature = "ui")]
        assert!(scene.group_rank(3) < scene.group_rank(1));
        assert_eq!(scene.nodes(point(-200., 0.)), [0, 1, 3]);
        assert_eq!(scene.nodes(point(-200., 1.)), [1, 3]);
        assert_eq!(scene.path(0).start, Vec2::new(-140., -20.));
        assert!(scene.overview().is_empty());
        assert!(!scene.prepare(&flow, route));

        let request = view.release(&flow, drop).unwrap();
        flow.apply(request, None).unwrap();
        assert!(!scene.matches(flow.revision(), route));
        assert!(scene.prepare(&flow, route));
        assert_eq!(scene.path(0).start, Vec2::new(-140., 980.));
        assert!(scene.nodes(point(-200., 0.)).is_empty());
        assert_eq!(scene.nodes(point(-200., 1000.)), [0, 1, 3]);

        let replacement =
            Flow::try_new(vec![card(1, 0., 0.), card(4, 500., 40.)], vec![wire(1, 4)]).unwrap();
        assert!(scene.prepare(&replacement, route));
        assert_eq!(scene.path(0).start, Vec2::new(100., 40.));
        assert!(scene.groups().is_empty());
        let empty = Flow::<(), ()>::try_new(vec![], vec![]).unwrap();
        assert!(scene.prepare(&empty, route));
        assert_eq!(scene.bounds(), None);
        assert!(scene.nodes(point(0., 0.)).is_empty());
        assert!(scene.edges(point(100., 40.)).is_empty());
    }

    #[test]
    fn offscreen_endpoints_zero_area_wires_and_return_leads_are_pickable() {
        let flow = Flow::try_new(
            vec![
                card(1, -1e30, -40.),
                card(2, 1e30, -40.),
                card(3, -100., -1040.),
                card(4, 0., 960.),
                card(5, 100., 200.),
                card(6, 200., 200.),
            ],
            vec![wire(1, 2), wire(2, 1), wire(3, 4), wire(5, 6), wire(6, 5)],
        )
        .unwrap();
        let mut scene = Scene::default();
        for route in ROUTES {
            assert!(scene.prepare(&flow, route));
            assert!(scene.nodes(point(0., 0.)).is_empty());
            assert_eq!(scene.edges(point(0., 0.)), [0, 1, 2]);
            assert_eq!(scene.edges(point(200., 240.)), [3, 4]);
            assert!(scene.path(3).hit_test(Vec2::new(200., 240.), 0.));
            let lead = scene.edges(point(320., 240.));
            if route == Route::Straight {
                assert!(lead.is_empty());
            } else {
                assert_eq!(lead, [4]);
            }
        }
    }

    #[test]
    fn overview_preserves_distant_clusters_even_when_one_axis_rounds_to_a_point() {
        let cards = (0..300)
            .map(|id| {
                let x = if id % 2 == 0 { -f32::MAX } else { f32::MAX };
                card(id, x, f32::MAX)
            })
            .collect();
        let flow = Flow::<(), ()>::try_new(cards, vec![]).unwrap();
        let mut scene = Scene::default();
        scene.prepare(&flow, Route::Straight);
        let left = point(-f32::MAX, f32::MAX);
        let right = point(f32::MAX, f32::MAX);
        assert_eq!(scene.bounds(), Some(left.union(right)));
        assert_eq!(scene.overview(), &[left, right]);
        assert_eq!(scene.nodes(left), (0..300).step_by(2).collect::<Vec<_>>());
    }

    fn grid(cols: usize, rows: usize) -> Flow<(), ()> {
        let mut nodes = Vec::with_capacity(cols * rows);
        let mut edges = Vec::with_capacity((cols - 1) * rows);
        for row in 0..rows {
            for col in 0..cols {
                let id = (row * cols + col) as u64;
                let x = (col as f32 - (cols / 2) as f32) * 220.;
                let y = (row as f32 - (rows / 2) as f32) * 160. + (col % 2) as f32 * 30.;
                nodes.push(card(id, x, y));
                if col > 0 {
                    edges.push(if row % 2 == 0 {
                        wire(id - 1, id)
                    } else {
                        wire(id, id - 1)
                    });
                }
            }
        }
        Flow::try_new(nodes, edges).unwrap()
    }

    fn panes() -> [Rect; 20] {
        std::array::from_fn(|i| {
            let min = Vec2::new(i as f32 * 190. - 2300., (i * 7 % 20) as f32 * 82. - 1080.);
            Rect::new(min, min + Vec2::new(1160., 730.))
        })
    }

    type Candidates = (Vec<usize>, Vec<usize>);

    // Reference the live, uncached renderer: visit all nodes and route every wire
    // from its two displayed world anchors before testing its conservative bounds.
    fn exhaustive(flow: &Flow<(), ()>, state: &FlowState, route: Route, area: Rect) -> Candidates {
        let mut nodes = Vec::new();
        for (i, node) in flow.nodes().iter().enumerate() {
            let min = state.position(flow, node);
            let frame = Rect::new(min, min + state.size(flow, node));
            if area.intersects(frame) {
                nodes.push(i);
            }
        }
        let mut edges = Vec::new();
        for (i, edge) in flow.edges().iter().enumerate() {
            let c = edge.connection;
            let a = state.world_anchor(flow, c.source).unwrap();
            let b = state.world_anchor(flow, c.target).unwrap();
            if area.intersects(route.route(a, b).bounds) {
                edges.push(i);
            }
        }
        (nodes, edges)
    }

    #[test]
    fn indexed_candidates_and_paths_match_live_routes_in_document_order() {
        let flow = grid(21, 15);
        let state = FlowState::default();
        let mut scene = Scene::default();
        for route in ROUTES {
            assert!(!scene.matches(flow.revision(), route));
            assert!(scene.prepare(&flow, route));
            assert!(scene.matches(flow.revision(), route));
            assert_eq!(scene.bounds(), state.bounds(&flow));
            assert!(scene.overview().len() <= 256);
            assert_eq!(
                scene.overview().iter().copied().reduce(Rect::union),
                scene.bounds()
            );
            for area in panes() {
                assert_eq!(
                    (scene.nodes(area), scene.edges(area)),
                    exhaustive(&flow, &state, route, area),
                    "{route:?} in {area:?}"
                );
            }
            for (i, edge) in flow.edges().iter().enumerate() {
                let c = edge.connection;
                let a = state.world_anchor(&flow, c.source).unwrap();
                let b = state.world_anchor(&flow, c.target).unwrap();
                let live = route.route(a, b);
                let cached = scene.path(i);
                assert_eq!(cached.start, live.start);
                assert_eq!(cached.segments, live.segments);
                assert_eq!(cached.bounds, live.bounds);
                assert_eq!(cached.label, live.label);
            }
        }
    }

    #[test]
    #[ignore = "CPU query measurement, not frame timing"]
    fn measure_scene_queries() {
        use std::{
            hash::{DefaultHasher, Hash, Hasher},
            time::Instant,
        };

        let flow = grid(64, 40);
        let state = FlowState::default();
        let route = Route::SmoothStep;
        let panes = panes();
        let start = Instant::now();
        let live = panes.map(|area| exhaustive(&flow, &state, route, area));
        let exhaustive_time = start.elapsed();

        let mut scene = Scene::default();
        let start = Instant::now();
        assert!(scene.prepare(&flow, route));
        let build_time = start.elapsed();
        let start = Instant::now();
        let indexed = panes.map(|area| {
            assert!(!scene.prepare(&flow, route));
            (scene.nodes(area), scene.edges(area))
        });
        let warm_time = start.elapsed();

        let checksum = |results: &[Candidates]| {
            let mut hash = DefaultHasher::new();
            results.hash(&mut hash);
            hash.finish()
        };
        assert_eq!(live, indexed);
        let digest = checksum(&indexed);
        assert_eq!(checksum(&live), digest);
        let node_hits: usize = indexed.iter().map(|(nodes, _)| nodes.len()).sum();
        let edge_hits: usize = indexed.iter().map(|(_, edges)| edges.len()).sum();
        println!(
            "scene CPU: {} nodes, {} wires, {} pans, {route:?}; exhaustive {exhaustive_time:?} \
             ({} routes), build {build_time:?} ({} routes), warm {warm_time:?} (0 routes); \
             candidates: {node_hits} nodes, {edge_hits} wires; checksum {digest:016x}",
            flow.nodes().len(),
            flow.edges().len(),
            panes.len(),
            flow.edges().len() * panes.len(),
            scene.paths.len(),
        );
    }
}
