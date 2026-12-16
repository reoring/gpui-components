//! Excalidraw freedraw ink: the closed outline Excalidraw fills with the stroke
//! colour (`getFreeDrawSvgPath` in `packages/element/src/shape.ts`).
//!
//! Pressure-sensitive strokes follow perfect-freehand 1.2.0 `getStroke` with
//! Excalidraw's options; `strokeOptions.variability: "constant"` strokes follow
//! `@excalidraw/laser-pointer`. Both are ported operation for operation in f64,
//! including the float-accumulating loops, so caps, joins and corner fans land
//! where Excalidraw puts them. The outline is then smoothed the way
//! `getSvgPathFromStroke` does: quadratic curves through the midpoints.
//!
//! The outline overlaps itself (the end cap sweeps one and a half turns), so it
//! must be filled with the non-zero winding rule. Work and memory are linear in
//! the number of points; every sweep is capped.

use super::sketch::{Layer, Op};
use gc_diagram_model::{Vec2 as V, excalidraw::Shape};
use std::f64::consts::PI;
use std::iter::{once, successors};

type P = [f64; 2];

pub(super) fn stroke(shape: &Shape) -> Layer {
    let width = f64::from(shape.width);
    let streamline = f64::from(shape.streamline);
    let ops = if shape.constant_width {
        laser(shape.points(), width, streamline)
    } else {
        perfect(
            shape.points(),
            &shape.pressures,
            shape.simulate_pressure,
            width,
            streamline,
        )
    };
    Layer {
        ops,
        color: shape.stroke,
        width: 0.,
        dash: None,
    }
}

// --- perfect-freehand (variable width) --------------------------------------

/// Excalidraw `VARIABLE_WIDTH_FREEDRAW`.
const SIZE_FACTOR: f64 = 4.25;
const THINNING: f64 = 0.6;
const SMOOTHING: f64 = 0.5;
/// perfect-freehand constants.
const RATE_OF_PRESSURE_CHANGE: f64 = 0.275;
const FIXED_PI: f64 = PI + 0.0001;
const STEP_13: f64 = 1. / 13.;
const STEP_29: f64 = 1. / 29.;

struct StrokePoint {
    point: P,
    pressure: f64,
    vector: P,
    distance: f64,
    running: f64,
}

fn perfect(
    points: &[V],
    pressures: &[f32],
    simulate: bool,
    width: f64,
    streamline: f64,
) -> Vec<Op> {
    let size = width * SIZE_FACTOR;
    // `getStroke` returns nothing for a non-positive size.
    if size <= 0. || size.is_nan() {
        return Vec::new();
    }
    // Excalidraw substitutes `[[0, 0, 0.5]]` for an empty pressure stroke.
    let fallback = points.is_empty();
    if fallback && simulate {
        return Vec::new();
    }
    let origin = [V::ZERO];
    let points = if fallback { &origin[..] } else { points };
    // A missing or invalid pressure is `undefined` in JS: `undefined >= 0` fails
    // and perfect-freehand's default applies, so -1 stands for it here.
    let pressure = |i: usize| {
        if simulate {
            -1.
        } else if fallback {
            0.5
        } else {
            pressures.get(i).map_or(-1., |&p| f64::from(p))
        }
    };
    let raw = |i: usize| -> P { [f64::from(points[i].x), f64::from(points[i].y)] };

    // `getStrokePoints`: two inputs become five interpolated ones (without
    // pressure); one input gets a neighbour one unit away (keeping its pressure).
    let n = points.len();
    let count = match n {
        1 => 2,
        2 => 5,
        _ => n,
    };
    let input = |i: usize| -> (P, f64) {
        match (n, i) {
            (_, 0) => (raw(0), pressure(0)),
            (1, _) => (add(raw(0), [1., 1.]), pressure(0)),
            (2, _) => (lrp(raw(0), raw(1), i as f64 / 4.), -1.),
            _ => (raw(i), pressure(i)),
        }
    };
    let t = 0.15 + (1. - streamline) * 0.85;
    let (first, first_pressure) = input(0);
    let mut stroke = Vec::with_capacity(count);
    stroke.push(StrokePoint {
        point: first,
        pressure: if first_pressure >= 0. {
            first_pressure
        } else {
            0.25
        },
        vector: [1., 1.],
        distance: 0.,
        running: 0.,
    });
    let mut reached_minimum = false;
    let mut running = 0.;
    let mut prev = first;
    let max = count - 1;
    for i in 1..count {
        let (target, pressure) = input(i);
        // `last: true`: the final input is used as is.
        let point = if i == max {
            target
        } else {
            lrp(prev, target, t)
        };
        if point == prev {
            continue;
        }
        let distance = (point[1] - prev[1]).hypot(point[0] - prev[0]);
        running += distance;
        // Wait for the stroke to leave the start (running length keeps growing
        // from the first point even for skipped samples, as upstream).
        if i < max && !reached_minimum {
            if running < size {
                continue;
            }
            reached_minimum = true;
        }
        stroke.push(StrokePoint {
            point,
            pressure: if pressure >= 0. { pressure } else { 0.5 },
            vector: uni(sub(prev, point)),
            distance,
            running,
        });
        prev = point;
    }
    stroke[0].vector = stroke.get(1).map_or([0., 0.], |s| s.vector);

    // `getStrokeOutlinePoints`, no tapers, both caps.
    let len = stroke.len();
    let last = &stroke[len - 1];
    let total = last.running;
    let min_distance = (size * SMOOTHING).powi(2);
    let radius_of = |p: f64| size * ((0.5 - THINNING * (0.5 - p)) * PI / 2.).sin();
    let simulated = |prev: f64, s: &StrokePoint| {
        let sp = (s.distance / size).min(1.);
        let rp = (1. - sp).min(1.);
        (prev + (rp - prev) * (sp * RATE_OF_PRESSURE_CHANGE)).min(1.)
    };
    let mut prev_pressure = stroke.iter().take(10).fold(stroke[0].pressure, |acc, s| {
        let p = if simulate {
            simulated(acc, s)
        } else {
            s.pressure
        };
        (acc + p) / 2.
    });
    let mut radius = radius_of(last.pressure);
    let mut first_radius = None;
    let mut prev_vector = stroke[0].vector;
    let (mut pl, mut pr) = (stroke[0].point, stroke[0].point);
    let mut prev_sharp = false;
    let mut left = Vec::with_capacity(len);
    let mut right = Vec::with_capacity(len);
    for (i, s) in stroke.iter().enumerate() {
        if i < len - 1 && total - s.running < 3. {
            continue;
        }
        let pressure = if simulate {
            simulated(prev_pressure, s)
        } else {
            s.pressure
        };
        radius = radius_of(pressure);
        if first_radius.is_none() {
            first_radius = Some(radius);
        }
        radius = radius.max(0.01);

        let next_vector = if i < len - 1 {
            stroke[i + 1].vector
        } else {
            s.vector
        };
        let next_dpr = if i < len - 1 {
            dpr(s.vector, next_vector)
        } else {
            1.
        };
        let sharp = dpr(s.vector, prev_vector) < 0. && !prev_sharp;
        let next_sharp = next_dpr < 0.;
        if sharp || next_sharp {
            // Sharp corner: a half-turn fan around the point on both sides.
            let offset = mul(per(prev_vector), radius);
            for t in sweep(0., STEP_13, |t| t <= 1.) {
                pl = rot_around(sub(s.point, offset), s.point, FIXED_PI * t);
                left.push(pl);
                pr = rot_around(add(s.point, offset), s.point, FIXED_PI * -t);
                right.push(pr);
            }
            if next_sharp {
                prev_sharp = true;
            }
            continue;
        }
        prev_sharp = false;
        if i == len - 1 {
            let offset = mul(per(s.vector), radius);
            left.push(sub(s.point, offset));
            right.push(add(s.point, offset));
            continue;
        }
        let offset = mul(per(lrp(next_vector, s.vector, next_dpr)), radius);
        let tl = sub(s.point, offset);
        if i <= 1 || dist2(pl, tl) > min_distance {
            left.push(tl);
            pl = tl;
        }
        let tr = add(s.point, offset);
        if i <= 1 || dist2(pr, tr) > min_distance {
            right.push(tr);
            pr = tr;
        }
        prev_pressure = pressure;
        prev_vector = s.vector;
    }

    let first = stroke[0].point;
    if len == 1 {
        // A dot: every sample sat on the first point.
        let last_point = add(first, [1., 1.]);
        let r = match first_radius {
            Some(r) if r != 0. && !r.is_nan() => r,
            _ => radius,
        };
        let start = add(first, mul(uni(per(sub(first, last_point))), -r));
        let dot = sweep(STEP_13, STEP_13, |t| t <= 1.)
            .map(|t| rot_around(start, first, FIXED_PI * 2. * t));
        return path(dot, 16);
    }
    let last_point = last.point;
    let start_cap =
        sweep(STEP_13, STEP_13, |t| t <= 1.).map(|t| rot_around(right[0], first, FIXED_PI * t));
    let direction = per([-last.vector[0], -last.vector[1]]);
    let end_start = add(last_point, mul(direction, radius));
    // One and a half turns, so a sharp final turn still gets a round end.
    let end_cap = sweep(STEP_29, STEP_29, |t| t < 1.)
        .map(|t| rot_around(end_start, last_point, FIXED_PI * 3. * t));
    let capacity = left.len() + right.len() + 48;
    path(
        left.iter()
            .copied()
            .chain(end_cap)
            .chain(right.iter().rev().copied())
            .chain(start_cap),
        capacity,
    )
}

// --- laser-pointer (constant width) -----------------------------------------

/// Excalidraw `CONSTANT_WIDTH_FREEDRAW.SIZE_FACTOR`; pressure is pinned to 1.
const LASER_SIZE_FACTOR: f64 = 1.4;
const LASER_STEP: f64 = PI / 16.;
const CORNER_MAX_ANGLE: f64 = 75.;

fn laser(points: &[V], width: f64, streamline: f64) -> Vec<Op> {
    let size = width * LASER_SIZE_FACTOR;
    // `addPoint`: drop raw repeats, then pull each sample towards the previous
    // smoothed one.
    let mut pts: Vec<P> = Vec::with_capacity(points.len());
    let mut last_raw = None;
    for p in points {
        let raw = [f64::from(p.x), f64::from(p.y)];
        if last_raw == Some(raw) {
            continue;
        }
        last_raw = Some(raw);
        let point = match pts.last() {
            Some(&prev) if streamline > 0. => lrp(prev, raw, 1. - streamline),
            _ => raw,
        };
        pts.push(point);
    }
    let len = pts.len();
    let unit = |theta: f64| rot([1., 0.], theta);
    match len {
        0 => return Vec::new(),
        1 => {
            if size < 0.5 {
                return Vec::new();
            }
            let c = pts[0];
            let ring = sweep(0., LASER_STEP, |t| t <= PI * 2.)
                .map(|t| add(c, mul(unit(t), size)))
                .chain(once(add(c, [size, 0.])));
            return path(ring, 34);
        }
        2 => {
            if size < 0.5 {
                return Vec::new();
            }
            let (c, n) = (pts[0], pts[1]);
            let start = angle(c, [c[0], c[1] - 100.], n);
            let pill = sweep(start, LASER_STEP, |t| t <= PI + start)
                .map(|t| add(c, mul(unit(t), size)))
                .chain(
                    sweep(PI + start, LASER_STEP, |t| t <= PI * 2. + start)
                        .map(|t| add(n, mul(unit(t), size))),
                )
                .chain(once(add(c, mul(unit(start), size))));
            return path(pill, 38);
        }
        _ => {}
    }
    // A zero size hides every point; without `keepHead` nothing is drawn.
    if size == 0. {
        return Vec::new();
    }

    let mut forward = Vec::with_capacity(len);
    let mut backward = Vec::with_capacity(len);
    let mut prev_speed = 0.;
    for i in 1..len - 1 {
        let (p, c, n) = (pts[i - 1], pts[i], pts[i + 1]);
        let d = dist(p, c);
        let speed = prev_speed + (d - prev_speed) * 0.2;

        let dir_pc = norm(sub(p, c));
        let dir_nc = norm(sub(n, c));
        let p1_dir_pc = rot(dir_pc, PI / 2.);
        let p2_dir_pc = rot(dir_pc, -PI / 2.);
        let p1_dir_nc = rot(dir_nc, PI / 2.);
        let p2_dir_nc = rot(dir_nc, -PI / 2.);
        let p1_pc = add(c, mul(p1_dir_pc, size));
        let p2_pc = add(c, mul(p2_dir_pc, size));
        let p1_nc = add(c, mul(p1_dir_nc, size));
        let p2_nc = add(c, mul(p2_dir_nc, size));
        let ft_dir = add(p1_dir_pc, p2_dir_nc);
        let bt_dir = add(p2_dir_pc, p1_dir_nc);
        let pa_pc = add(
            c,
            mul(
                if mag(ft_dir) == 0. {
                    dir_pc
                } else {
                    norm(ft_dir)
                },
                size,
            ),
        );
        let pa_nc = add(
            c,
            mul(
                if mag(bt_dir) == 0. {
                    dir_nc
                } else {
                    norm(bt_dir)
                },
                size,
            ),
        );

        let c_angle = norm_angle(angle(c, p, n));
        let variance = if speed > 35. { 0.5 } else { 1. };
        let corner = CORNER_MAX_ANGLE / 180. * PI * variance;
        if c_angle.abs() < corner {
            // Sharp turn: a round join on the outer side.
            let turn = norm_angle(PI - c_angle).abs();
            if turn == 0. {
                continue;
            }
            let rising = sweep(0., turn / 4., |t| t <= turn);
            let falling = sweep(turn, -turn / 4., |t| t >= 0.);
            if c_angle < 0. {
                let arm = mul(p1_dir_pc, size);
                backward.extend([p2_pc, pa_nc]);
                forward.extend(rising.map(|t| add(c, rot(arm, t))));
                backward.extend(falling.map(|t| add(c, rot(arm, t))));
                backward.extend([pa_nc, p1_nc]);
            } else {
                let arm = mul(p1_dir_pc, -size);
                forward.extend([p1_pc, pa_pc]);
                backward.extend(rising.map(|t| add(c, rot(arm, -t))));
                forward.extend(falling.map(|t| add(c, rot(arm, -t))));
                forward.extend([pa_pc, p2_nc]);
            }
        } else {
            forward.push(pa_pc);
            backward.push(pa_nc);
        }
        prev_speed = speed;
    }

    let (first, second) = (pts[0], pts[1]);
    let (penultimate, ultimate) = (pts[len - 2], pts[len - 1]);
    let pp_dir_fs = rot(norm(sub(second, first)), -PI / 2.);
    let pp_dir_pu = rot(norm(sub(penultimate, ultimate)), PI / 2.);
    let start_cap: Vec<P> = if size > 0.1 {
        let mut cap: Vec<P> = sweep(0., LASER_STEP, |t| t <= PI)
            .map(|t| add(first, rot(mul(pp_dir_fs, size), -t)))
            .collect();
        cap.push(add(first, mul(pp_dir_fs, -size)));
        cap.reverse();
        cap
    } else {
        vec![first]
    };
    let end_cap: Vec<P> = sweep(0., LASER_STEP, |t| t <= PI * 3.)
        .map(|t| add(ultimate, rot(mul(pp_dir_pu, -size), -t)))
        .collect();
    let capacity = start_cap.len() + forward.len() + end_cap.len() + backward.len() + 1;
    path(
        start_cap
            .iter()
            .copied()
            .chain(forward)
            .chain(end_cap.into_iter().rev())
            .chain(backward.into_iter().rev())
            .chain(once(start_cap[0])),
        capacity,
    )
}

// --- outline to path ---------------------------------------------------------

/// `getSvgPathFromStroke`: `M p0 Q p0 mid(p0,p1) p1 mid(p1,p2) … pn mid(pn,p0) L p0 Z`,
/// with each quadratic raised to a cubic. Non-finite points (a zero-length
/// direction upstream) are skipped instead of truncating the path.
fn path(outline: impl Iterator<Item = P>, capacity: usize) -> Vec<Op> {
    let mut points = outline
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .map(|[x, y]| V::new(x as f32, y as f32));
    let Some(first) = points.next() else {
        return Vec::new();
    };
    let mut ops = Vec::with_capacity(capacity + 3);
    ops.push(Op::Move(first));
    let (mut pen, mut control) = (first, first);
    for point in points {
        let end = (control + point) * 0.5;
        ops.push(quad(pen, control, end));
        (pen, control) = (end, point);
    }
    ops.push(quad(pen, control, (control + first) * 0.5));
    ops.push(Op::Line(first));
    ops.push(Op::Close);
    ops
}

fn quad(from: V, control: V, to: V) -> Op {
    Op::Cubic(
        from + (control - from) * (2. / 3.),
        to + (control - to) * (2. / 3.),
        to,
    )
}

// --- vector helpers (perfect-freehand / laser-pointer semantics) -------------

/// `for (t = from; keep(t); t += step)`, accumulating like the JS loops, capped
/// so a degenerate step can never spin.
fn sweep(from: f64, step: f64, keep: impl Fn(f64) -> bool) -> impl Iterator<Item = f64> {
    successors(Some(from), move |t| Some(t + step))
        .take_while(move |&t| keep(t))
        .take(64)
}

fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}

fn mul(a: P, n: f64) -> P {
    [a[0] * n, a[1] * n]
}

fn per(a: P) -> P {
    [a[1], -a[0]]
}

fn dpr(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn dist2(a: P, b: P) -> f64 {
    let d = sub(a, b);
    d[0] * d[0] + d[1] * d[1]
}

fn uni(a: P) -> P {
    let len = a[0].hypot(a[1]);
    [a[0] / len, a[1] / len]
}

fn lrp(a: P, b: P, t: f64) -> P {
    add(a, mul(sub(b, a), t))
}

fn rot_around(a: P, c: P, r: f64) -> P {
    let (s, co) = r.sin_cos();
    let (px, py) = (a[0] - c[0], a[1] - c[1]);
    [px * co - py * s + c[0], px * s + py * co + c[1]]
}

fn rot(a: P, r: f64) -> P {
    let (s, c) = r.sin_cos();
    [c * a[0] - s * a[1], s * a[0] + c * a[1]]
}

fn mag(a: P) -> f64 {
    (a[0] * a[0] + a[1] * a[1]).sqrt()
}

fn norm(a: P) -> P {
    let m = mag(a);
    [a[0] / m, a[1] / m]
}

fn dist(a: P, b: P) -> f64 {
    mag(sub(b, a))
}

fn angle(p: P, p1: P, p2: P) -> f64 {
    (p2[1] - p[1]).atan2(p2[0] - p[0]) - (p1[1] - p[1]).atan2(p1[0] - p[0])
}

fn norm_angle(a: f64) -> f64 {
    a.sin().atan2(a.cos())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_diagram_model::excalidraw::Kind;

    fn shape(points: &[(f32, f32)]) -> Shape {
        let mut shape = Shape::new(Kind::Freedraw, V::new(10., 20.));
        for &(x, y) in points.iter().skip(1) {
            shape.draw_to(V::ZERO, V::new(x, y)).unwrap();
        }
        shape.width = 2.;
        shape.simulate_pressure = false;
        shape.pressures.clear();
        shape.constant_width = false;
        shape.streamline = 0.5;
        shape
    }

    fn line(n: usize) -> Vec<(f32, f32)> {
        (0..n).map(|i| (i as f32 * 5., 0.)).collect()
    }

    fn ends(ops: &[Op]) -> Vec<V> {
        ops.iter()
            .filter_map(|op| match *op {
                Op::Move(p) | Op::Line(p) | Op::Cubic(_, _, p) => Some(p),
                Op::Close => None,
            })
            .collect()
    }

    fn bounds(ops: &[Op]) -> (V, V) {
        ends(ops).into_iter().fold(
            (V::new(f32::MAX, f32::MAX), V::new(f32::MIN, f32::MIN)),
            |(lo, hi), p| {
                (
                    V::new(lo.x.min(p.x), lo.y.min(p.y)),
                    V::new(hi.x.max(p.x), hi.y.max(p.y)),
                )
            },
        )
    }

    fn assert_closed(ops: &[Op]) {
        assert!(ops.len() >= 4);
        let Op::Move(first) = ops[0] else {
            panic!("outline starts with a move")
        };
        assert!(matches!(ops[ops.len() - 2], Op::Line(p) if p == first));
        assert!(matches!(ops[ops.len() - 1], Op::Close));
        assert!(ends(ops).iter().all(|p| p.x.is_finite() && p.y.is_finite()));
    }

    #[test]
    fn pen_body_is_a_solid_fill_in_the_stroke_colour() {
        let mut shape = shape(&line(10));
        shape.dash = Some([8., 8.]);
        shape.stroke = 0x1971c2ff;
        shape.fill = 0xb2f2bbff;
        let layer = stroke(&shape);
        assert_eq!(layer.color, 0x1971c2ff);
        assert_eq!(layer.width, 0.);
        assert!(layer.dash.is_none());
        assert_closed(&layer.ops);
    }

    #[test]
    fn single_point_draws_a_round_dot_in_both_pressure_modes() {
        for simulate in [false, true] {
            let mut shape = shape(&[(0., 0.)]);
            shape.simulate_pressure = simulate;
            let layer = stroke(&shape);
            assert_closed(&layer.ops);
            let (lo, hi) = bounds(&layer.ops);
            let size = hi - lo;
            assert!(size.x > 4. && size.y > 4., "{simulate}: {size:?}");
            assert!(size.x < 20. && size.y < 20., "{simulate}: {size:?}");
        }
    }

    #[test]
    fn coincident_samples_collapse_to_a_circle_of_the_first_radius() {
        let ops = perfect(&[V::ZERO; 3], &[], false, 2., 0.5);
        assert_closed(&ops);
        // Missing pressure on the first point is perfect-freehand's 0.25.
        let r = (2. * SIZE_FACTOR * ((0.5 - THINNING * 0.25) * PI / 2.).sin()) as f32;
        let far = ends(&ops).iter().map(|p| p.length()).fold(0., f32::max);
        assert!(far <= r + 1e-3 && far > r * 0.9, "{far} vs {r}");
    }

    #[test]
    fn real_pressure_widens_the_stroke() {
        let height = |pressure: f32| {
            let mut shape = shape(&line(21));
            shape.pressures = vec![pressure; 21];
            let (lo, hi) = bounds(&stroke(&shape).ops);
            hi.y - lo.y
        };
        let (light, heavy) = (height(0.1), height(1.));
        assert!(heavy > light * 1.5, "{light} vs {heavy}");
    }

    #[test]
    fn missing_pressures_take_the_default() {
        let mut short = shape(&line(21));
        short.pressures = vec![0.7];
        let mut full = short.clone();
        full.pressures = (0..21).map(|i| if i == 0 { 0.7 } else { 0.5 }).collect();
        let ops = stroke(&short).ops;
        assert_closed(&ops);
        assert_eq!(ends(&ops), ends(&stroke(&full).ops));
    }

    #[test]
    fn simulated_pressure_tapers_with_speed() {
        let mut slow = shape(&(0..61).map(|i| (i as f32, 0.)).collect::<Vec<_>>());
        slow.simulate_pressure = true;
        let mut fast = shape(&(0..7).map(|i| (i as f32 * 10., 0.)).collect::<Vec<_>>());
        fast.simulate_pressure = true;
        let height = |s: &Shape| {
            let (lo, hi) = bounds(&stroke(s).ops);
            hi.y - lo.y
        };
        assert!(height(&slow) > height(&fast), "slow strokes are thicker");
    }

    #[test]
    fn constant_width_keeps_a_uniform_round_ended_band() {
        let mut shape = shape(&line(21));
        shape.constant_width = true;
        let ops = stroke(&shape).ops;
        assert_closed(&ops);
        let (lo, hi) = bounds(&ops);
        let half = (2. * LASER_SIZE_FACTOR) as f32;
        assert!(
            (hi.y - half).abs() < 0.05 && (lo.y + half).abs() < 0.05,
            "{lo:?} {hi:?}"
        );
        // The start cap reaches one radius behind the first point.
        assert!((lo.x + half).abs() < 0.1, "{lo:?}");
        assert!(hi.x > 90.);
    }

    #[test]
    fn constant_width_dots_and_hairlines() {
        let mut dot = shape(&[(0., 0.)]);
        dot.constant_width = true;
        let ops = stroke(&dot).ops;
        assert_closed(&ops);
        let r = (2. * LASER_SIZE_FACTOR) as f32;
        assert!(ends(&ops).iter().all(|p| p.length() <= r + 1e-3));

        let mut pair = shape(&[(0., 0.), (10., 0.)]);
        pair.constant_width = true;
        assert_closed(&stroke(&pair).ops);

        dot.width = 0.2;
        assert!(stroke(&dot).ops.is_empty(), "laser hides sizes under 0.5");
    }

    #[test]
    fn zero_width_draws_nothing() {
        let mut shape = shape(&line(10));
        shape.width = 0.;
        assert!(stroke(&shape).ops.is_empty());
        shape.constant_width = true;
        assert!(stroke(&shape).ops.is_empty());
    }

    #[test]
    fn output_is_linear_in_the_input() {
        let zigzag: Vec<_> = (0..4000)
            .map(|i| (i as f32 * 3., if i % 2 == 0 { 0. } else { 40. }))
            .collect();
        for constant in [false, true] {
            let mut shape = shape(&zigzag);
            shape.constant_width = constant;
            let ops = stroke(&shape).ops;
            assert_closed(&ops);
            assert!(ops.len() <= 32 * zigzag.len() + 128, "{}", ops.len());
        }
    }
}
