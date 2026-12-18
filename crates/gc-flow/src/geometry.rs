use crate::{EdgePath, EdgeRouter, MiniMap, Rect, Route, Segment, Segments, Vec2};
use smallvec::smallvec;

impl Rect {
    /// The corners can be supplied in either order, independently on each axis.
    pub fn new(a: Vec2, b: Vec2) -> Self {
        Self {
            min: Vec2::new(a.x.min(b.x), a.y.min(b.y)),
            max: Vec2::new(a.x.max(b.x), a.y.max(b.y)),
        }
    }

    pub fn size(self) -> Vec2 {
        self.max - self.min
    }

    pub fn center(self) -> Vec2 {
        Vec2::new(
            self.min.x.midpoint(self.max.x),
            self.min.y.midpoint(self.max.y),
        )
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            min: Vec2::new(self.min.x.min(other.min.x), self.min.y.min(other.min.y)),
            max: Vec2::new(self.max.x.max(other.max.x), self.max.y.max(other.max.y)),
        }
    }

    /// Include touching edges, including horizontal or vertical paths of zero area.
    pub fn intersects(self, other: Self) -> bool {
        self.min.x <= other.max.x
            && other.min.x <= self.max.x
            && self.min.y <= other.max.y
            && other.min.y <= self.max.y
    }

    pub fn contains(self, other: Self) -> bool {
        self.min.x <= other.min.x
            && self.min.y <= other.min.y
            && self.max.x >= other.max.x
            && self.max.y >= other.max.y
    }
}

fn positive_size(size: Vec2) -> bool {
    size.x > 0. && size.y > 0. && size.x.is_finite() && size.y.is_finite()
}

/// Center world bounds in a pane-local frame with `padding` logical pixels on each side.
/// A collapsed world axis imposes no zoom limit; a collapsed frame cannot be fitted.
pub fn fit_transform(
    world: Rect,
    frame: Rect,
    padding: f32,
    min_zoom: f32,
    max_zoom: f32,
) -> Option<(f32, Vec2)> {
    let room = frame.size() - Vec2::new(padding, padding) * 2.;
    let size = world.size();
    if !positive_size(room)
        || padding < 0.
        || size.x < 0.
        || size.y < 0.
        || !size.x.is_finite()
        || !size.y.is_finite()
        || !(min_zoom > 0. && min_zoom <= max_zoom && max_zoom.is_finite())
    {
        return None;
    }
    let zoom = (room.x / size.x)
        .min(room.y / size.y)
        .clamp(min_zoom, max_zoom);
    let translation = frame.center() - world.center() * zoom;
    (translation.x.is_finite() && translation.y.is_finite()).then_some((zoom, translation))
}

impl MiniMap {
    /// Fit both the diagram and the currently visible world, even after panning past the nodes.
    pub fn new(world: Rect, viewport: Rect, frame: Rect, pane_size: Vec2) -> Option<Self> {
        if !positive_size(pane_size) {
            return None;
        }
        let size = frame.size();
        let padding = (size.x.min(size.y) * 0.1).min(8.);
        let (scale, translation) = fit_transform(
            world.union(viewport),
            frame,
            padding,
            f32::MIN_POSITIVE,
            f32::MAX,
        )?;
        Some(Self {
            scale,
            translation,
            pane_size,
        })
    }

    pub fn screen(self, world: Vec2) -> Vec2 {
        world * self.scale + self.translation
    }

    /// The pointer is relative to the pane, not the minimap's top-left corner.
    pub fn world(self, local: Vec2) -> Vec2 {
        (local - self.translation) * self.scale.recip()
    }
}

// Adapted from xyflow `packages/system/src/utils/edges/{bezier-edge,smoothstep-edge}.ts`
// at a50bf035631cc993177a5d93745363433bba71ab (MIT, see LICENSE-xyflow).
// Only right-hand outputs and left-hand inputs are needed. All lengths are world units.
impl EdgeRouter for Route {
    fn route(&self, source: Vec2, target: Vec2) -> EdgePath {
        let mut bounds = Rect::new(source, target);
        // The cubic's controls are symmetric and the steps split at the midpoint.
        let mut label = bounds.center();
        let segments = match self {
            Route::Straight => smallvec![Segment::Line(target)],
            Route::Bezier => {
                let dx = target.x - source.x;
                let offset = if dx >= 0. {
                    0.5 * dx
                } else {
                    0.25 * 25. * (-dx).sqrt()
                };
                let a = Vec2::new(source.x + offset, source.y);
                let b = Vec2::new(target.x - offset, target.y);
                // The control hull contains the whole curve, including backward overshoot.
                bounds = bounds.union(Rect::new(a, b));
                smallvec![Segment::Cubic(a, b, target)]
            }
            Route::Step | Route::SmoothStep => {
                const GAP: f32 = 20.;
                let rounded = *self == Route::SmoothStep;
                let exit = Vec2::new(source.x + GAP, source.y);
                let entry = Vec2::new(target.x - GAP, target.y);
                if source.y == target.y && source.x <= target.x {
                    smallvec![Segment::Line(target)]
                } else if exit.x <= entry.x {
                    steps(
                        &[
                            source,
                            Vec2::new(label.x, source.y),
                            Vec2::new(label.x, target.y),
                            target,
                        ],
                        rounded,
                    )
                } else {
                    // Keep both horizontal leads. On a level return, detour above them
                    // rather than doubling back along the same line through the handles.
                    if source.y == target.y {
                        label.y -= GAP;
                    }
                    let a = Vec2::new(exit.x, label.y);
                    let b = Vec2::new(entry.x, label.y);
                    bounds = bounds.union(Rect::new(a, b));
                    steps(&[source, exit, a, b, entry, target], rounded)
                }
            }
        };
        EdgePath {
            start: source,
            segments,
            bounds,
            label,
        }
    }
}

fn steps(points: &[Vec2], rounded: bool) -> Segments {
    if !rounded {
        return points[1..].iter().copied().map(Segment::Line).collect();
    }
    let mut segments = Segments::new();
    let mut last = points[0];
    for turn in points.windows(3) {
        let corner = turn[1];
        let before = turn[0] - corner;
        let after = turn[2] - corner;
        // Both legs are axis-aligned. Adjacent bends can each use at most half a leg.
        let length = |v: Vec2| v.x.abs() + v.y.abs();
        let radius = (0.5 * length(before).min(length(after))).min(5.);
        let trim =
            |v: Vec2| corner + Vec2::new(v.x.clamp(-radius, radius), v.y.clamp(-radius, radius));
        let start = trim(before);
        let end = trim(after);
        if start != last {
            segments.push(Segment::Line(start));
        }
        if start != end {
            segments.push(Segment::Quadratic(corner, end));
        }
        last = end;
    }
    segments.push(Segment::Line(points[points.len() - 1]));
    segments
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(actual: Vec2, expected: Vec2) {
        assert!(
            (actual - expected).length() < 0.001,
            "{actual:?} != {expected:?}"
        );
    }

    #[test]
    fn reverse_marquee_includes_touching_but_not_partly_contained_frames() {
        let area = Rect::new(Vec2::new(10., -20.), Vec2::new(-30., 40.));
        let touching = Rect::new(Vec2::new(-30., 40.), Vec2::new(-40., 60.));
        assert!(area.intersects(touching));
        assert!(!area.contains(touching));
        assert!(area.union(touching).contains(area));
        assert!(!area.intersects(Rect::new(Vec2::new(-31., 1.), Vec2::new(-40., 5.))));
    }

    #[test]
    fn fit_clamps_before_centering_in_an_inset_frame() {
        let world = Rect::new(Vec2::new(-180., -80.), Vec2::new(20., 20.));
        let frame = Rect::new(Vec2::new(30., 50.), Vec2::new(370., 270.));
        for (min, max, expected) in [(0.5, 2., 1.5), (0.25, 1., 1.), (2., 4., 2.)] {
            let (scale, offset) = fit_transform(world, frame, 20., min, max).unwrap();
            assert_eq!(scale, expected);
            near(
                Vec2::new(-80., -30.) * scale + offset,
                Vec2::new(200., 160.),
            );
        }
        let line = Rect::new(Vec2::new(-20., 0.), Vec2::new(-20., 100.));
        assert_eq!(fit_transform(line, frame, 10., 0.5, 4.).unwrap().0, 2.);
        assert!(fit_transform(world, line, 0., 0.5, 2.).is_none());
        assert!(fit_transform(world, frame, 110., 0.5, 2.).is_none());
        assert!(fit_transform(world, frame, 0., 2., 0.5).is_none());
    }

    #[test]
    fn minimap_includes_distant_viewport_and_inverts_pane_coordinates() {
        let world = Rect::new(Vec2::new(-300., -50.), Vec2::new(-100., 150.));
        let viewport = Rect::new(Vec2::new(-50., -150.), Vec2::new(550., 250.));
        let frame = Rect::new(Vec2::new(675., 400.), Vec2::new(875., 540.));
        let pane = Vec2::new(900., 600.);
        let map = MiniMap::new(world, viewport, frame, pane).unwrap();
        near(map.world(Vec2::new(775., 470.)), Vec2::new(125., 50.));
        for p in [world.min, world.max, viewport.min, viewport.max] {
            let q = map.screen(p);
            assert!(frame.min.x < q.x && q.x < frame.max.x);
            assert!(frame.min.y < q.y && q.y < frame.max.y);
            near(map.world(q), p);
        }
        let empty = Rect::new(frame.min, frame.min);
        assert!(MiniMap::new(world, viewport, empty, pane).is_none());
        assert!(MiniMap::new(world, viewport, frame, Vec2::ZERO).is_none());
    }

    const ROUTES: [Route; 4] = [
        Route::Straight,
        Route::Bezier,
        Route::Step,
        Route::SmoothStep,
    ];

    #[test]
    fn paths_cross_the_pane_even_when_both_handles_are_offscreen() {
        let pane = Rect::new(Vec2::new(-30., -20.), Vec2::new(30., 20.));
        let source = Vec2::new(-120., -50.);
        let target = Vec2::new(120., 50.);
        for route in ROUTES {
            let path = route.route(source, target);
            assert!(path.bounds.intersects(pane));
            near(path.label, Vec2::ZERO);
            near(path.start, source);
            let end = match *path.segments.last().unwrap() {
                Segment::Line(p) | Segment::Quadratic(_, p) | Segment::Cubic(_, _, p) => p,
            };
            near(end, target);
        }
    }

    #[test]
    fn coincident_handles_have_finite_bounds_and_label() {
        let p = Vec2::new(-20., -10.);
        for route in ROUTES {
            let path = route.route(p, p);
            near(path.label, p);
            assert_eq!(path.bounds, Rect::new(p, p));
        }
    }

    #[test]
    fn backward_cubic_includes_both_control_extremes() {
        let target = Vec2::new(-104., 50.);
        let path = Route::Bezier.route(Vec2::new(-40., -30.), target);
        let [Segment::Cubic(a, b, end)] = path.segments.as_slice() else {
            panic!("expected a cubic");
        };
        near(*a, Vec2::new(10., -30.));
        near(*b, Vec2::new(-154., 50.));
        near(*end, target);
        near(path.label, Vec2::new(-72., 10.));
        assert!(path.bounds.contains(Rect::new(*a, *b)));
    }

    #[test]
    fn backward_steps_leave_and_enter_horizontally_without_retracing() {
        let source = Vec2::new(-20., 15.);
        let target = Vec2::new(-100., 15.);
        for route in [Route::Step, Route::SmoothStep] {
            let path = route.route(source, target);
            assert!(path.bounds.max.x > source.x && path.bounds.min.x < target.x);
            assert!(path.label.y < source.y);
            assert!(path.bounds.contains(Rect::new(path.label, path.label)));
            let mut last = source;
            let mut on_return = false;
            for segment in path.segments {
                match segment {
                    Segment::Line(p) => {
                        assert!(p.x == last.x || p.y == last.y);
                        if p.x < last.x {
                            near((last + p) * 0.5, path.label);
                            on_return = true;
                        }
                        last = p;
                    }
                    Segment::Quadratic(_, p) if route == Route::SmoothStep => last = p,
                    _ => panic!("unexpected step segment"),
                }
            }
            assert!(on_return);
            near(last, target);
        }
    }

    #[test]
    fn rounded_corners_share_a_short_leg_without_crossing() {
        let path = Route::SmoothStep.route(Vec2::new(-40., -5.), Vec2::new(60., -1.));
        let [
            Segment::Line(a),
            Segment::Quadratic(b, c),
            Segment::Quadratic(d, e),
            Segment::Line(_),
        ] = path.segments.as_slice()
        else {
            panic!("expected two adjoining rounded bends");
        };
        near(*a, Vec2::new(8., -5.));
        near(*b, Vec2::new(10., -5.));
        near(*c, Vec2::new(10., -3.));
        near(*d, Vec2::new(10., -1.));
        near(*e, Vec2::new(12., -1.));
        near(path.label, *c);
    }
}
