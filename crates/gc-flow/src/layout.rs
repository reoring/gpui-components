use std::collections::HashMap;

use crate::{Edit, EditRequest, Flow, FlowError, NodeId, Rect, Vec2, core::finite};

const GAP: Vec2 = Vec2::new(96., 48.);

struct Unit {
    root: NodeId,
    bounds: Rect,
    inputs: Vec<usize>,
    outputs: Vec<usize>,
}

impl<N, E> Flow<N, E> {
    /// Propose a single left-to-right layout of the document's roots. Each root
    /// moves with its entire subtree, reserving space for all expanded frames.
    pub fn auto_layout(&self) -> Result<Option<EditRequest>, FlowError> {
        self.auto_layout_at(Vec2::ZERO)
    }

    /// Lay out the roots with the top left of the combined content bounds at
    /// `origin` in world space. Descendants may extend above or left of their root.
    pub fn auto_layout_at(&self, origin: Vec2) -> Result<Option<EditRequest>, FlowError> {
        if !finite(origin) {
            return Err(FlowError::InvalidStructure);
        }
        let roots = self.nodes().iter().filter(|n| n.parent.is_none()).count();
        if roots < 2 {
            return Ok(None);
        }

        // Accumulate offsets locally: subtracting two rounded world positions
        // would make a unit's bounds depend on where the previous layout put it.
        let mut units: Vec<Unit> = Vec::with_capacity(roots);
        let mut members = HashMap::with_capacity(self.nodes().len());
        for &id in self.parents_first() {
            let node = self.node(id).unwrap();
            let member = if let Some(parent) = node.parent {
                let (index, offset): (usize, Vec2) = members[&parent];
                let min = offset + node.position;
                let max = min + node.size;
                if !finite(max) {
                    return Err(FlowError::InvalidGeometry(id));
                }
                let unit = &mut units[index];
                unit.bounds = unit.bounds.union(Rect::new(min, max));
                (index, min)
            } else {
                units.push(Unit {
                    root: id,
                    bounds: Rect::new(Vec2::ZERO, node.size),
                    inputs: Vec::new(),
                    outputs: Vec::new(),
                });
                (units.len() - 1, Vec2::ZERO)
            };
            members.insert(id, member);
        }
        for edge in self.edges() {
            let source = members[&edge.connection.source.node].0;
            let target = members[&edge.connection.target.node].0;
            if source != target {
                units[source].outputs.push(target);
                units[target].inputs.push(source);
            }
        }

        // Measure columns in document traversal order, then turn each size into
        // a placement cursor, centering shorter columns alongside the tallest.
        let ranks = ranks(&units);
        let mut columns = vec![Vec2::ZERO; *ranks.iter().max().unwrap()];
        let mut height = 0_f32;
        for (unit, &rank) in units.iter().zip(&ranks) {
            let column = &mut columns[rank - 1];
            let size = unit.bounds.size();
            column.x = column.x.max(size.x);
            column.y += size.y + GAP.y;
            height = height.max(column.y);
        }
        let mut x = 0.;
        for column in &mut columns {
            let cursor = Vec2::new(x, (height - column.y) * 0.5);
            x += column.x + GAP.x;
            *column = cursor;
        }
        // A forward sweep keeps independent pairs from crossing just because their
        // sinks were created in the opposite order. Ignore edges inside a cycle.
        let mut order: Vec<_> = (0..units.len()).collect();
        order.sort_unstable_by_key(|&i| (ranks[i], i));
        let mut rows = vec![0.; units.len()];
        let mut moves = Vec::new();
        for layer in order.chunk_by_mut(|&a, &b| ranks[a] == ranks[b]) {
            let rank = ranks[layer[0]];
            if rank > 1 && layer.len() > 1 {
                for &i in layer.iter() {
                    let mut sum = 0_f64;
                    let mut count = 0;
                    for &input in &units[i].inputs {
                        if ranks[input] < rank {
                            sum += rows[input];
                            count += 1;
                        }
                    }
                    rows[i] = sum / count.max(1) as f64;
                }
                layer.sort_unstable_by(|&a, &b| rows[a].total_cmp(&rows[b]).then(a.cmp(&b)));
            }
            let cursor = &mut columns[rank - 1];
            for &i in layer.iter() {
                let unit = &units[i];
                // Keep row ordering and spacing independent of the world origin.
                let end = *cursor + unit.bounds.size();
                let min = origin + *cursor;
                let max = origin + end;
                if !finite(max) || max.x <= min.x || max.y <= min.y {
                    return Err(FlowError::InvalidGeometry(unit.root));
                }
                let position = min - unit.bounds.min;
                if self.world_position(unit.root) != Some(position) {
                    moves.push((unit.root, position));
                }
                rows[i] = cursor.y.midpoint(end.y) as f64;
                cursor.y = end.y + GAP.y;
            }
        }
        Ok((!moves.is_empty()).then_some(EditRequest {
            base: self.revision(),
            edit: Edit::Move(moves),
        }))
    }
}

// Iterative Kosaraju. The reverse pass visits strongly connected components
// in dependency order, so it can rank them without building another graph.
fn ranks(units: &[Unit]) -> Vec<usize> {
    let mut seen = vec![false; units.len()];
    let mut order = Vec::with_capacity(units.len());
    let mut stack = Vec::new();
    for start in 0..units.len() {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        stack.push((start, units[start].outputs.iter()));
        while let Some((i, outputs)) = stack.last_mut() {
            if let Some(&next) = outputs.next() {
                if !seen[next] {
                    seen[next] = true;
                    stack.push((next, units[next].outputs.iter()));
                }
            } else {
                order.push(*i);
                stack.pop();
            }
        }
    }

    // Finished ranks start at one. Internal edges see zero until the whole
    // component is known, leaving only external predecessors to advance it.
    let mut ranks = vec![0; units.len()];
    let mut component = Vec::new();
    for start in order.into_iter().rev() {
        if !seen[start] {
            continue;
        }
        seen[start] = false;
        component.push(start);
        let mut previous = 0;
        let mut i = 0;
        while i < component.len() {
            for &input in &units[component[i]].inputs {
                previous = previous.max(ranks[input]);
                if seen[input] {
                    seen[input] = false;
                    component.push(input);
                }
            }
            i += 1;
        }
        for member in component.drain(..) {
            ranks[member] = previous + 1;
        }
    }
    ranks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Connection, Edge, EdgeId, Endpoint, Handle, History, Node, NodeShape, Role, Socket,
    };

    fn card(id: u64) -> Node<()> {
        Node {
            id: NodeId(id),
            shape: NodeShape::Card,
            collapsed: false,
            kind: "Card".into(),
            parent: None,
            position: Vec2::new(-37.8, 122.3),
            min_size: Vec2::new(20., 20.),
            size: Vec2::new(121.3, 87.2),
            handles: [Role::Target, Role::Source]
                .map(|role| Handle {
                    role,
                    key: 0,
                    offset: 0.5,
                    socket: Socket(0),
                    single: false,
                })
                .into(),
            data: (),
        }
    }

    fn graph(nodes: Vec<Node<()>>, wires: &[(u64, u64)]) -> Flow<(), ()> {
        let endpoint = |id, role| Endpoint {
            node: NodeId(id),
            role,
            key: 0,
        };
        let edges = wires
            .iter()
            .enumerate()
            .map(|(i, &(from, to))| Edge {
                id: EdgeId(i as u64),
                connection: Connection {
                    source: endpoint(from, Role::Source),
                    target: endpoint(to, Role::Target),
                },
                data: (),
            })
            .collect();
        Flow::try_new(nodes, edges).unwrap()
    }

    fn bounds(flow: &Flow<(), ()>, id: u64) -> Rect {
        let min = flow.world_position(NodeId(id)).unwrap();
        Rect::new(min, min + flow.node(NodeId(id)).unwrap().size)
    }

    #[test]
    fn fork_and_join_clear_expanded_cards_relays_and_disconnected_nodes() {
        let mut tall = card(2);
        tall.collapsed = true;
        tall.size = Vec2::new(417.4, 309.7);
        let mut relay = card(3);
        relay.shape = NodeShape::Reroute;
        relay.handles[0].single = true;
        relay.size = Vec2::new(44., 24.);
        let wires = [(1, 4), (1, 3), (2, 4), (3, 4), (1, 2)];
        let mut flow = graph(vec![card(4), tall, card(5), relay, card(1)], &wires);
        let plan = flow.auto_layout().unwrap().unwrap();
        flow.apply(plan, None).unwrap();
        for (from, to) in wires {
            assert!(bounds(&flow, from).max.x < bounds(&flow, to).min.x);
        }
        assert_eq!(bounds(&flow, 2).min.x, bounds(&flow, 3).min.x);
        for i in 1..=5 {
            for j in 1..i {
                assert!(!bounds(&flow, i).intersects(bounds(&flow, j)));
            }
        }
        assert_eq!(flow.auto_layout(), Ok(None));
    }

    #[test]
    fn reversed_sink_creation_order_does_not_cross_parallel_wires() {
        let mut flow = graph(vec![card(1), card(2), card(4), card(3)], &[(1, 3), (2, 4)]);
        let plan = flow.auto_layout().unwrap().unwrap();
        flow.apply(plan, None).unwrap();
        assert!(bounds(&flow, 1).max.y < bounds(&flow, 2).min.y);
        assert!(bounds(&flow, 3).max.y < bounds(&flow, 4).min.y);
        assert_eq!(flow.auto_layout(), Ok(None));
    }

    #[test]
    fn cycles_preserve_upstream_and_downstream_ranks_in_either_wire_order() {
        let nodes = vec![card(5), card(3), card(1), card(4), card(2)];
        let mut wires = [(1, 2), (2, 3), (3, 2), (3, 4), (4, 5), (5, 4)];
        let mut flow = graph(nodes.clone(), &wires);
        let plan = flow.auto_layout().unwrap().unwrap();
        wires.reverse();
        let other = graph(nodes, &wires).auto_layout().unwrap().unwrap();
        assert_eq!(plan.edit, other.edit);
        flow.apply(plan, None).unwrap();
        for (a, b) in [(2, 3), (4, 5)] {
            assert_eq!(bounds(&flow, a).min.x, bounds(&flow, b).min.x);
            assert!(!bounds(&flow, a).intersects(bounds(&flow, b)));
        }
        assert!(bounds(&flow, 1).max.x < bounds(&flow, 2).min.x);
        assert!(bounds(&flow, 3).max.x < bounds(&flow, 4).min.x);
        assert_eq!(flow.auto_layout(), Ok(None));
    }

    #[test]
    fn drilled_layout_anchors_content_and_keeps_document_order_on_repeat() {
        let mut scope = card(7);
        scope.shape = NodeShape::Group;
        scope.handles.clear();
        scope.position = Vec2::new(545., 165.);
        scope.size = Vec2::new(800., 640.);
        let mut frame = scope.clone();
        frame.id = NodeId(9);
        frame.parent = Some(scope.id);
        frame.size = Vec2::new(210., 150.);
        let mut child = card(1);
        child.parent = Some(frame.id);
        child.position = Vec2::new(-33., -18.);
        let mut second = card(6);
        second.parent = Some(scope.id);
        let mut third = card(2);
        third.parent = Some(scope.id);
        let outside = card(8);
        let mut flow = graph(
            vec![scope.clone(), frame, child, second, third, outside.clone()],
            &[],
        );
        let mut projection = crate::Projection::default();
        projection.prepare(&flow, Some(scope.id)).unwrap();
        let origin = flow.world_position(scope.id).unwrap() + Flow::<(), ()>::GROUP_INSET;
        let plan = projection
            .view(&flow)
            .auto_layout_at(origin)
            .unwrap()
            .unwrap();
        let request = projection.translate(&flow, plan).unwrap();
        flow.apply(request, None).unwrap();

        assert_eq!(bounds(&flow, 1).min, Vec2::new(569., 229.));
        assert!(bounds(&flow, 9).max.y < bounds(&flow, 6).min.y);
        assert!(bounds(&flow, 6).max.y < bounds(&flow, 2).min.y);
        assert_eq!(flow.world_position(outside.id), Some(outside.position));
        assert_eq!(flow.world_position(scope.id), Some(scope.position));
        assert_eq!(flow.node(scope.id).unwrap().size, scope.size);
        projection.prepare(&flow, Some(scope.id)).unwrap();
        assert_eq!(projection.view(&flow).auto_layout_at(origin), Ok(None));
    }

    #[test]
    fn layout_rejects_nonfinite_origins_and_unrepresentable_world_bounds() {
        let empty = graph(vec![], &[]);
        assert_eq!(
            empty.auto_layout_at(Vec2::new(0., f32::NAN)),
            Err(FlowError::InvalidStructure)
        );
        let flow = graph(vec![card(1), card(2)], &[]);
        assert_eq!(
            flow.auto_layout_at(Vec2::new(f32::MAX, 0.)),
            Err(FlowError::InvalidGeometry(NodeId(1)))
        );
    }

    #[test]
    fn outlying_descendants_move_rigidly_in_one_undoable_step() {
        let mut outer = card(2);
        outer.shape = NodeShape::Group;
        outer.handles.clear();
        let mut inner = outer.clone();
        inner.id = NodeId(3);
        inner.parent = Some(outer.id);
        inner.position = Vec2::new(17.6, -145.8);
        let mut left = card(4);
        left.parent = Some(inner.id);
        left.position = Vec2::new(-461.1, 51.2);
        let mut right = card(5);
        right.parent = Some(inner.id);
        right.position = Vec2::new(397.2, 214.9);
        let mut nodes = vec![left, right, inner, outer];
        assert_eq!(graph(vec![], &[]).auto_layout(), Ok(None));
        assert_eq!(graph(nodes.clone(), &[(4, 5)]).auto_layout(), Ok(None));
        nodes.extend([card(1), card(6)]);
        let mut flow = graph(nodes.clone(), &[(1, 4), (4, 5), (5, 6)]);
        let plan = flow.auto_layout().unwrap().unwrap();
        let Edit::Move(moves) = &plan.edit else {
            panic!("layout must be a move");
        };
        assert!(
            moves
                .iter()
                .all(|(id, _)| flow.node(*id).unwrap().parent.is_none())
        );
        let mut history = History::new(4);
        history.apply(&mut flow, plan, None).unwrap();
        assert!(bounds(&flow, 1).max.x < bounds(&flow, 4).min.x);
        assert!(bounds(&flow, 5).max.x < bounds(&flow, 6).min.x);
        for child in nodes.iter().filter(|n| n.parent.is_some()) {
            let moved = flow.node(child.id).unwrap();
            assert_eq!(
                (moved.parent, moved.position),
                (child.parent, child.position)
            );
        }
        assert_eq!(flow.auto_layout(), Ok(None));
        assert!(history.undo(&mut flow));
        for node in nodes {
            assert_eq!(flow.node(node.id).unwrap().position, node.position);
        }
        assert!(history.redo(&mut flow));
        assert_eq!(flow.auto_layout(), Ok(None));
    }
}
