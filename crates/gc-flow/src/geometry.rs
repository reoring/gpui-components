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

impl EdgePath {
    /// World position at a fraction of the routed length, clamped to the two ends.
    /// Chords approximate distance only; the returned point is on the original segment.
    pub fn point_at(&self, progress: f32) -> Vec2 {
        if progress <= 0. || progress.is_nan() {
            return self.start;
        }
        if progress >= 1. {
            return self.segments.last().map_or(self.start, |s| s.end());
        }
        if let [line @ Segment::Line(_)] = self.segments.as_slice() {
            return line.evaluate(self.start, progress);
        }

        // Walk twice rather than allocating a lookup table for arbitrary custom routes.
        let mut from = self.start;
        let mut total = 0.;
        for &segment in &self.segments {
            total += segment.chord_lengths(from).sum::<f64>();
            from = segment.end();
        }

        let mut remaining = total * f64::from(progress);
        from = self.start;
        for &segment in &self.segments {
            let lengths = segment.chord_lengths(from);
            let count = lengths.len() as f64;
            for (i, length) in lengths.enumerate() {
                if length > 0. && remaining <= length {
                    let t = (i as f64 + remaining / length) / count;
                    return segment.evaluate(from, t as f32);
                }
                remaining -= length;
            }
            from = segment.end();
        }
        from
    }

    /// Pick the routed centerline. Both the point and the tolerance are in world units.
    pub fn hit_test(&self, world: Vec2, tolerance: f32) -> bool {
        if tolerance < 0. || !tolerance.is_finite() {
            return false;
        }
        let radius = Vec2::new(tolerance, tolerance);
        if !self.bounds.intersects(Rect {
            min: world - radius,
            max: world + radius,
        }) {
            return false;
        }

        const MAX_DEPTH: u8 = 16;
        let tolerance = f64::from(tolerance);
        let mut from = self.start;
        for &segment in &self.segments {
            let (to, hit) = match segment {
                Segment::Line(to) => (
                    to,
                    segment_distance_squared(world, from, to) <= tolerance * tolerance,
                ),
                Segment::Quadratic(a, to) => {
                    (to, hit_curve([from, a, to], world, tolerance, MAX_DEPTH))
                }
                Segment::Cubic(a, b, to) => {
                    (to, hit_curve([from, a, b, to], world, tolerance, MAX_DEPTH))
                }
            };
            if hit {
                return true;
            }
            from = to;
        }
        false
    }
}

impl Segment {
    fn end(self) -> Vec2 {
        match self {
            Self::Line(p) | Self::Quadratic(_, p) | Self::Cubic(_, _, p) => p,
        }
    }

    fn evaluate(self, from: Vec2, t: f32) -> Vec2 {
        if t == 1. {
            return self.end();
        }
        let mix = |a: Vec2, b: Vec2| a + (b - a) * t;
        match self {
            Self::Line(to) => mix(from, to),
            Self::Quadratic(a, to) => mix(mix(from, a), mix(a, to)),
            Self::Cubic(a, b, to) => {
                let middle = mix(a, b);
                mix(mix(mix(from, a), middle), mix(middle, mix(b, to)))
            }
        }
    }

    fn chord_lengths(self, mut from: Vec2) -> impl ExactSizeIterator<Item = f64> {
        // Equal parameter intervals, not equal distances. Rounded steps only have
        // short quadratic bends; a cubic can span the pane and double back.
        let count = match self {
            Self::Line(_) => 1,
            Self::Quadratic(..) => 16,
            Self::Cubic(..) => 64,
        };
        let start = from;
        (0..count).map(move |i| {
            let to = self.evaluate(start, (i + 1) as f32 / count as f32);
            let dx = f64::from(to.x) - f64::from(from.x);
            let dy = f64::from(to.y) - f64::from(from.y);
            from = to;
            (dx * dx + dy * dy).sqrt()
        })
    }
}

// Widen before taking products so squared distances stay finite for long wires.
fn segment_distance_squared(point: Vec2, a: Vec2, b: Vec2) -> f64 {
    let dx = f64::from(b.x) - f64::from(a.x);
    let dy = f64::from(b.y) - f64::from(a.y);
    let x = f64::from(point.x) - f64::from(a.x);
    let y = f64::from(point.y) - f64::from(a.y);
    let along = x * dx + y * dy;
    if along <= 0. {
        // Also covers coincident endpoints.
        return x * x + y * y;
    }
    let length_squared = dx * dx + dy * dy;
    if along >= length_squared {
        let x = f64::from(point.x) - f64::from(b.x);
        let y = f64::from(point.y) - f64::from(b.y);
        return x * x + y * y;
    }
    let cross = x * dy - y * dx;
    cross * cross / length_squared
}

fn hit_curve<const N: usize>(mut left: [Vec2; N], world: Vec2, tolerance: f64, depth: u8) -> bool {
    let a = left[0];
    let b = left[N - 1];
    let distance = segment_distance_squared(world, a, b).sqrt();
    // The control hull bounds the curve's deviation from the finite chord. Conversely
    // the curve projects onto the entire chord. Only split if that error can change
    // the hit decision, including for collinear controls beyond either endpoint.
    let margin = distance - tolerance;
    if depth == 0
        || left[1..N - 1]
            .iter()
            .all(|&p| segment_distance_squared(p, a, b) <= margin * margin)
    {
        return distance <= tolerance;
    }

    // De Casteljau at t = 1/2. Each row leaves one point on each child.
    let mut right = left;
    for row in 1..N {
        for i in (row..N).rev() {
            let p = left[i - 1];
            let q = left[i];
            left[i] = Vec2::new(p.x.midpoint(q.x), p.y.midpoint(q.y));
        }
        right[N - 1 - row] = left[N - 1];
    }
    hit_curve(left, world, tolerance, depth - 1) || hit_curve(right, world, tolerance, depth - 1)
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
    fn progress_follows_the_painted_route_and_clamps_at_the_handles() {
        let start = Vec2::new(-8., 16.);
        let end = Vec2::new(152., 80.);
        for route in ROUTES {
            let path = route.route(start, end);
            for t in [-1., 0.] {
                assert_eq!(path.point_at(t), start);
            }
            for t in [1., 2.] {
                assert_eq!(path.point_at(t), end);
            }
            let mut previous = start;
            for i in 1..=16 {
                let point = path.point_at(i as f32 / 16.);
                assert!(path.hit_test(point, 0.01), "{route:?}: {point:?}");
                assert!((point - previous).length() > 5., "{route:?}");
                previous = point;
            }
            near(route.route(start, start).point_at(0.4), start);
        }
    }

    #[test]
    fn progress_weights_unequal_legs_and_inverts_curve_speed() {
        let end = Vec2::new(80., 80.);
        let straight = Route::Straight.route(Vec2::ZERO, end);
        near(straight.point_at(0.25), end * 0.25);
        // Legs of length 40, 80, 40. Rounding puts the first bend's midpoint
        // at the same fraction of the shorter path.
        let step = Route::Step.route(Vec2::ZERO, end);
        near(step.point_at(0.25), Vec2::new(40., 0.));
        near(step.point_at(0.625), Vec2::new(40., 60.));
        let rounded = Route::SmoothStep.route(Vec2::ZERO, end);
        near(rounded.point_at(0.25), Vec2::new(38.75, 1.25));

        // At parameter 1/4 this vertical cubic only reaches y=20.
        let cubic = Route::Bezier.route(Vec2::ZERO, Vec2::new(0., 128.));
        assert!((cubic.point_at(0.25).y - 32.).abs() < 0.05);
    }

    #[test]
    fn progress_travels_out_and_back_even_on_a_level_return() {
        let start = Vec2::new(64., 0.);
        for route in [Route::Bezier, Route::Step, Route::SmoothStep] {
            let path = route.route(start, Vec2::ZERO);
            assert!(path.point_at(0.05).x > start.x);
            near(path.point_at(0.5), path.label);
            assert!(path.point_at(0.95).x < 0.);
        }
    }

    #[test]
    fn progress_skips_empty_runs_but_keeps_a_closed_curve() {
        let mut path = Route::Straight.route(Vec2::ZERO, Vec2::ZERO);
        path.segments.clear();
        near(path.point_at(0.5), Vec2::ZERO);
        path.segments = smallvec![
            Segment::Line(Vec2::ZERO),
            Segment::Quadratic(Vec2::new(0., 40.), Vec2::ZERO),
        ];
        near(path.point_at(0.5), Vec2::new(0., 20.));
        near(path.point_at(1.), Vec2::ZERO);
    }

    #[test]
    fn picks_follow_each_route_not_its_bounds_or_control_polygon() {
        let end = Vec2::new(128., 64.);
        let diagonal = Vec2::new(32., 16.);
        let corner = Vec2::new(64., 0.);
        // Exact samples at t = 1/4 on the cubic and t = 1/2 on the first rounded bend.
        let cubic = Vec2::new(38., 10.);
        let rounded = Vec2::new(62.75, 1.25);
        for (route, on, off) in [
            (Route::Straight, diagonal, cubic),
            (Route::Bezier, cubic, diagonal),
            (Route::Step, corner, rounded),
            (Route::SmoothStep, rounded, corner),
        ] {
            let path = route.route(Vec2::ZERO, end);
            assert!(path.hit_test(on, 0.01), "{route:?}");
            assert!(!path.hit_test(off, 1.), "{route:?}");
        }
    }

    #[test]
    fn backward_picks_include_overshoot_but_not_the_entire_hull() {
        let source = Vec2::new(64., 0.);
        let cubic = Route::Bezier.route(source, Vec2::ZERO);
        // Both controls lie on the same line as the endpoints, but outside the chord.
        assert!(cubic.hit_test(Vec2::new(73., 0.), 0.1));
        assert!(!cubic.hit_test(Vec2::new(80., 0.), 1.));
        for route in [Route::Step, Route::SmoothStep] {
            let path = route.route(source, Vec2::ZERO);
            assert!(path.hit_test(Vec2::new(32., -20.), 1.));
            assert!(!path.hit_test(Vec2::new(32., 0.), 1.));
        }
    }

    #[test]
    fn picks_use_a_closed_disk_at_endpoints_and_on_zero_length_paths() {
        let end = Vec2::new(16., 12.);
        let point = end + Vec2::new(3., 4.);
        for route in ROUTES {
            for start in [Vec2::ZERO, end] {
                let path = route.route(start, end);
                assert!(path.hit_test(end, 0.));
                assert!(path.hit_test(point, 5.));
                assert!(!path.hit_test(point, 4.9));
            }
        }
    }

    #[test]
    fn world_tolerance_preserves_screen_distance_on_diagonals_at_each_zoom() {
        // These paths have the same tangent at the midpoint.
        let normal = Vec2::new(-0.6, 0.8);
        for (route, height) in [(Route::Straight, 120.), (Route::Bezier, 60.)] {
            let end = Vec2::new(160., height);
            let path = route.route(Vec2::ZERO, end);
            for zoom in [0.5, 1., 2.] {
                let at = |pixels: f32| end * 0.5 + normal * (pixels / zoom);
                assert!(path.hit_test(at(6.9), 7. / zoom));
                assert!(!path.hit_test(at(7.1), 7. / zoom));
            }
        }
    }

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
