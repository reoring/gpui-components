use super::*;
use gc_flow::{HEADER_HEIGHT, Rect, over_minimap};
use smallvec::SmallVec;

impl Example {
    /// The request has been translated to leaves. Only placement uses the visible owners.
    pub(super) fn convert(
        &mut self,
        connection: Connection,
        edge: Option<EdgeId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<&'static str, String> {
        let view = self.visible();
        let pin = |leaf| {
            let ep = self.projection.project_endpoint(leaf)?;
            let at = self.state.anchor(view, ep)?;
            Some((ep.node, at, self.flow.handle(leaf)?.socket))
        };
        let (source, a, from) =
            pin(connection.source).ok_or("Cannot convert: source not visible")?;
        let (target, b, to) = pin(connection.target).ok_or("Cannot convert: target not visible")?;
        let (_, spec) = plugins::registry()
            .converter(from, to)
            .ok_or("No converter for these sockets")?;

        // A replacement retains the original downstream wire, including its identity.
        let id = NodeId(self.next_id);
        let next = self
            .next_id
            .checked_add(if edge.is_some() { 2 } else { 3 })
            .ok_or("No free identifiers")?;
        let upstream = EdgeId(self.next_id + 1);
        let downstream = edge.unwrap_or(EdgeId(self.next_id + 2));
        let parent = shared_group(view, source, target).or(self.scope());
        let origin = parent.map_or(Vec2::ZERO, |p| self.flow.world_position(p).unwrap());
        let zoom = self.state.zoom();
        let frames = view.nodes().iter().map(|node| {
            let min = self.state.screen(self.state.position(view, node));
            let mut size = self.state.size(view, node);
            // Expanded frames have usable interiors; compact groups are ordinary cards here.
            if node.shape == NodeShape::Group {
                size.y = HEADER_HEIGHT;
            }
            Rect {
                min,
                max: min + size * zoom,
            }
        });
        let (at, reveal) = slot(
            Rect::new(a, b).center(),
            spec.size * zoom,
            pane_size(window),
            frames,
        );
        let mut converter = spec.create(id, self.state.world(at) - origin, window, cx);
        converter.parent = parent;
        let change = self
            .flow
            .plan_conversion(connection, edge, converter, upstream, downstream, ())
            .map_err(|err| format!("Cannot convert: {err:?}"))?;
        self.change(change, next, [id])?;
        if reveal {
            self.reveal(id, window, cx);
        }
        Ok(spec.name)
    }
}

/// Walk both visible parent chains, switching heads once to cancel any depth difference.
fn shared_group(view: &Document, source: NodeId, target: NodeId) -> Option<NodeId> {
    let parent = |id| view.node(id).unwrap().parent;
    let (left, right) = (parent(source), parent(target));
    let (mut a, mut b) = (left, right);
    while a != b {
        a = a.map_or(right, parent);
        b = b.map_or(left, parent);
    }
    a
}

/// Find a free top-left corner in pane pixels, keeping the camera still whenever possible.
/// A completely full pane gets the closest free position beside it and a reveal on commit.
fn slot(center: Vec2, size: Vec2, pane: Vec2, frames: impl Iterator<Item = Rect>) -> (Vec2, bool) {
    const GAP: f32 = 16.;
    let inset = Vec2::new(GAP, GAP);
    let limit = pane - size - inset;
    let ideal = center - size * 0.5;
    let goal = Vec2::new(ideal.x.min(limit.x).max(GAP), ideal.y.min(limit.y).max(GAP));

    // Expand obstacles by the new card's dimensions. On each row, the remaining gaps
    // are exactly the legal x intervals; retain offscreen neighbours for the fallback.
    let mut blocked: SmallVec<[Rect; 8]> = frames
        .map(|frame| Rect {
            min: frame.min - size - inset,
            max: frame.max + inset,
        })
        .filter(|r| r.max.y > GAP && r.min.y < limit.y.max(GAP))
        .collect();
    blocked.sort_unstable_by(|a, b| a.min.x.total_cmp(&b.min.x));
    let mut best = (true, f32::INFINITY);
    let mut at = goal;
    let rows = ((limit.y - GAP) / GAP).ceil() as u32;
    let ys = (0..=rows).map(|i| (GAP + i as f32 * GAP).min(limit.y.max(GAP)));
    for y in std::iter::once(goal.y).chain(ys) {
        if !best.0 && (y - goal.y).abs() >= best.1 {
            continue;
        }
        let mut consider = |left: f32, right: f32| {
            if left > right {
                return;
            }
            let p = Vec2::new(goal.x.clamp(left, right), y);
            let hidden =
                p.x < GAP || p.x > limit.x || p.y > limit.y || over_minimap(pane, p + size);
            let score = (hidden, (p - goal).length());
            if score < best {
                best = score;
                at = p;
            }
        };
        let mut left = f32::NEG_INFINITY;
        for r in &blocked {
            if r.min.y < y && y < r.max.y {
                consider(left, r.min.x);
                left = left.max(r.max.x);
            }
        }
        consider(left, f32::INFINITY);
        if best == (false, 0.) {
            break;
        }
    }
    (at, best.0)
}

#[cfg(test)]
mod tests {
    use super::{Rect, Vec2, over_minimap, slot};

    #[test]
    fn crowded_wire_avoids_both_ends_and_the_card_in_the_next_row() {
        let pane = Vec2::new(984., 728.);
        let size = Vec2::new(196., 136.);
        let frames = [
            Rect::new(Vec2::new(320., 220.), Vec2::new(552., 390.)),
            Rect::new(Vec2::new(680., 158.), Vec2::new(912., 328.)),
            Rect::new(Vec2::new(460., 396.), Vec2::new(700., 566.)),
        ];
        let (at, reveal) = slot(Vec2::new(616., 284.), size, pane, frames.into_iter());
        let card = Rect::new(at, at + size);
        assert!(!reveal);
        assert!(Rect::new(Vec2::ZERO, pane).contains(card));
        assert!(frames.iter().all(|frame| !frame.intersects(card)));
        assert!(!over_minimap(pane, card.max));
    }

    #[test]
    fn converter_near_the_corner_stays_clear_of_the_minimap() {
        let pane = Vec2::new(984., 728.);
        let size = Vec2::new(200., 140.);
        let (at, reveal) = slot(Vec2::new(860., 570.), size, pane, std::iter::empty());
        assert!(!reveal);
        assert!(!over_minimap(pane, at + size));
    }

    #[test]
    fn full_pane_reveals_a_free_slot_instead_of_covering_a_card() {
        let pane = Vec2::new(600., 360.);
        let size = Vec2::new(200., 140.);
        let frame = Rect::new(Vec2::ZERO, pane);
        let (at, reveal) = slot(frame.center(), size, pane, std::iter::once(frame));
        assert!(reveal);
        assert!(!frame.intersects(Rect::new(at, at + size)));
    }
}
