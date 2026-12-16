//! Hachure and cross-hatch fills, ported from RoughJS `polygonHachureLines`
//! and the `hachure-fill` scan-line filler with Excalidraw's options
//! (`fillWeight = strokeWidth / 2`, `hachureGap = strokeWidth * 4`,
//! RoughJS default `hachureAngle = -41`).
//!
//! Work is bounded independently of the input: outlines are capped at
//! [`MAX_VERTICES`], each pass at [`MAX_SCANS`] scan lines and [`MAX_WORK`]
//! active-edge visits, and the whole scene at the caller's segment budget.

use super::sketch::{Layer, Op, Pen};
use gc_diagram_model::{
    Vec2 as V,
    excalidraw::{FillStyle, Shape},
};

/// Flattened outline vertices per shape; larger outlines are not hatched.
const MAX_VERTICES: usize = 8192;
/// Upper bound of line segments per flattened cubic.
const MAX_CURVE_STEPS: usize = 32;
/// Scan lines visited per hatch pass.
const MAX_SCANS: usize = 1 << 16;
/// Active-edge visits per hatch pass.
const MAX_WORK: usize = 1 << 21;
/// RoughJS default `hachureAngle`.
const HACHURE_ANGLE: f64 = -41.;

type Polygon = Vec<[f64; 2]>;

/// Rough hachure (or cross-hatch) strokes filling the closed `outline`, in
/// the same local coordinates. Each emitted segment consumes one unit of
/// `budget`; once it reaches zero the remaining lines are dropped.
pub(super) fn pattern(
    shape: &Shape,
    outline: &[Op],
    pen: &mut Pen,
    budget: &mut usize,
) -> Option<Layer> {
    let passes: &[f64] = match shape.fill_style {
        FillStyle::Solid => return None,
        FillStyle::Hachure => &[0.],
        FillStyle::CrossHatch => &[0., 90.],
    };
    if *budget == 0 || shape.fill & 0xff == 0 || !shape.width.is_finite() || shape.width <= 0. {
        return None;
    }
    let polygons = flatten(outline)?;
    let gap = (f64::from(shape.width) * 4.).max(0.1).round().max(1.);
    let mut ops = Vec::new();
    for extra in passes {
        if *budget == 0 {
            break;
        }
        // RoughJS draws one random number per pass before scanning.
        let step = if pen.roughness >= 1. && pen.next() > 0.7 {
            gap
        } else {
            1.
        };
        let angle = HACHURE_ANGLE + 90. + extra;
        for (start, end) in hachure(&polygons, gap, step, angle, *budget) {
            *budget -= 1;
            pen.line(&mut ops, start, end, true);
        }
    }
    (!ops.is_empty()).then(|| Layer {
        ops,
        color: shape.fill,
        width: shape.width / 2.,
        dash: None,
    })
}

/// Splits `outline` into closed polygons, flattening cubics. `None` for
/// non-finite or oversized outlines.
fn flatten(outline: &[Op]) -> Option<Vec<Polygon>> {
    let mut polygons: Vec<Polygon> = Vec::new();
    let mut current: Polygon = Vec::new();
    let mut count = 0usize;
    let mut push = |current: &mut Polygon, p: V| -> Option<()> {
        count += 1;
        (count <= MAX_VERTICES && p.x.is_finite() && p.y.is_finite())
            .then(|| current.push([f64::from(p.x), f64::from(p.y)]))
    };
    for op in outline {
        match *op {
            Op::Move(p) => {
                polygons.push(std::mem::take(&mut current));
                push(&mut current, p)?;
            }
            Op::Line(p) => push(&mut current, p)?,
            Op::Cubic(c1, c2, end) => {
                let Some(&[x, y]) = current.last() else {
                    push(&mut current, end)?;
                    continue;
                };
                let start = V::new(x as f32, y as f32);
                let length = (c1 - start).length() + (c2 - c1).length() + (end - c2).length();
                let steps = if length.is_finite() {
                    (length.sqrt().ceil() as usize).clamp(1, MAX_CURVE_STEPS)
                } else {
                    1
                };
                for i in 1..=steps {
                    let t = i as f32 / steps as f32;
                    let u = 1. - t;
                    let p = start * (u * u * u)
                        + c1 * (3. * u * u * t)
                        + c2 * (3. * u * t * t)
                        + end * (t * t * t);
                    push(&mut current, p)?;
                }
            }
            Op::Close => polygons.push(std::mem::take(&mut current)),
        }
    }
    polygons.push(current);
    polygons.retain(|polygon| polygon.len() >= 3);
    Some(polygons)
}

#[derive(Clone, Copy)]
struct Edge {
    ymin: f64,
    ymax: f64,
    x: f64,
    islope: f64,
}

struct Active {
    edge: Edge,
    /// Scan position at which RoughJS inserted the edge.
    inserted: f64,
    x: f64,
}

fn rotate([x, y]: [f64; 2], (sin, cos): (f64, f64)) -> [f64; 2] {
    [x * cos - y * sin, x * sin + y * cos]
}

/// `hachure-fill` scan lines at `degrees`, even-odd across all polygons,
/// at most `limit` lines. `step` is RoughJS' `hachureStepOffset` (1 or gap);
/// line positions are identical either way but edge `x` accumulation differs.
fn hachure(polygons: &[Polygon], gap: f64, step: f64, degrees: f64, limit: usize) -> Vec<(V, V)> {
    let forward = degrees.to_radians().sin_cos();
    let mut edges = Vec::new();
    for polygon in polygons {
        let points: Vec<[f64; 2]> = polygon.iter().map(|&p| rotate(p, forward)).collect();
        let closing = (points[0] != points[points.len() - 1])
            .then_some([points[points.len() - 1], points[0]]);
        let pairs = points.windows(2).map(|w| [w[0], w[1]]).chain(closing);
        for [p1, p2] in pairs {
            if p1[1] != p2[1] {
                let ymin = p1[1].min(p2[1]);
                edges.push(Edge {
                    ymin,
                    ymax: p1[1].max(p2[1]),
                    x: if ymin == p1[1] { p1[0] } else { p2[0] },
                    islope: (p2[0] - p1[0]) / (p2[1] - p1[1]),
                });
            }
        }
    }
    if edges.iter().any(|e| {
        !(e.ymin.is_finite() && e.ymax.is_finite() && e.x.is_finite() && e.islope.is_finite())
    }) {
        return Vec::new();
    }
    edges.sort_by(|a, b| {
        a.ymin
            .total_cmp(&b.ymin)
            .then(a.x.total_cmp(&b.x))
            .then(a.ymax.total_cmp(&b.ymax))
    });
    let Some(first) = edges.first() else {
        return Vec::new();
    };
    let y0 = first.ymin;
    let back = (-degrees).to_radians().sin_cos();
    let mut lines = Vec::new();
    let mut active: Vec<Active> = Vec::new();
    let mut next = 0;
    let mut index = 0f64;
    let (mut scans, mut work) = (0usize, 0usize);
    while lines.len() < limit && scans < MAX_SCANS && work < MAX_WORK {
        if active.is_empty() {
            let Some(edge) = edges.get(next) else { break };
            // Skip empty space directly to the next edge's first scan line.
            index = index.max(((edge.ymin - y0) / gap).ceil());
        }
        let y = y0 + index * gap;
        if !y.is_finite() {
            break;
        }
        while let Some(&edge) = edges.get(next).filter(|e| e.ymin <= y) {
            let inserted = y0 + step * ((edge.ymin - y0) / step).ceil();
            active.push(Active {
                edge,
                inserted,
                x: edge.x,
            });
            next += 1;
        }
        active.retain(|a| a.edge.ymax > y);
        for a in &mut active {
            a.x = a.edge.x + (y - a.inserted) * a.edge.islope;
        }
        active.sort_by(|a, b| a.x.total_cmp(&b.x));
        for [left, right] in active.as_chunks::<2>().0 {
            if lines.len() == limit {
                break;
            }
            let to = |x: f64| {
                let [x, y] = rotate([(x + 0.5).floor(), y], back);
                V::new(x as f32, y as f32)
            };
            lines.push((to(left.x), to(right.x)));
        }
        work += active.len().max(1);
        scans += 1;
        index += 1.;
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_diagram_model::excalidraw::Kind;

    fn pattern(shape: &Shape, outline: &[Op], budget: &mut usize) -> Option<Layer> {
        super::pattern(
            shape,
            outline,
            &mut Pen::new(shape.seed, shape.roughness),
            budget,
        )
    }

    fn square(min: f32, max: f32) -> Vec<Op> {
        vec![
            Op::Move(V::new(min, min)),
            Op::Line(V::new(max, min)),
            Op::Line(V::new(max, max)),
            Op::Line(V::new(min, max)),
            Op::Close,
        ]
    }

    fn shape(style: FillStyle) -> Shape {
        let mut shape = Shape::new(Kind::Rectangle, V::ZERO);
        shape.fill = 0xffc9c9ff;
        shape.width = 2.;
        shape.seed = 7;
        shape.roughness = 0.;
        shape.fill_style = style;
        shape
    }

    fn lines(outline: &[Op], degrees: f64) -> Vec<(V, V)> {
        hachure(&flatten(outline).unwrap(), 8., 1., degrees, usize::MAX)
    }

    #[test]
    fn skips_solid_and_transparent_fills() {
        let mut budget = 100;
        assert!(pattern(&shape(FillStyle::Solid), &square(0., 100.), &mut budget).is_none());
        let mut clear = shape(FillStyle::Hachure);
        clear.fill = 0;
        assert!(pattern(&clear, &square(0., 100.), &mut budget).is_none());
        assert_eq!(budget, 100);
    }

    #[test]
    fn hachure_uses_excalidraw_weight_and_consumes_budget() {
        let mut budget = 1000;
        let layer = pattern(&shape(FillStyle::Hachure), &square(0., 100.), &mut budget).unwrap();
        assert_eq!(
            (layer.color, layer.width, layer.dash),
            (0xffc9c9ff, 1., None)
        );
        let used = 1000 - budget;
        assert_eq!(used, lines(&square(0., 100.), 49.).len());
        // 100px square at 49 degrees spans ~141px across scan lines, gap 8.
        assert!((15..=20).contains(&used), "{used}");

        let mut cross = 1000;
        pattern(&shape(FillStyle::CrossHatch), &square(0., 100.), &mut cross).unwrap();
        assert_eq!(1000 - cross, used + lines(&square(0., 100.), 139.).len());
    }

    #[test]
    fn lines_follow_hachure_angle_and_stay_inside() {
        let found = lines(&square(0., 100.), 49.);
        for (a, b) in &found {
            for p in [a, b] {
                assert!(
                    p.x >= -1. && p.x <= 101. && p.y >= -1. && p.y <= 101.,
                    "{p:?}"
                );
            }
            let d = *b - *a;
            if d.length() > 4. {
                // Bottom-left to top-right, 49 degrees above the x axis.
                let angle = (-d.y).atan2(d.x).to_degrees();
                assert!(
                    (angle - 49.).abs() < 2. || (angle + 131.).abs() < 2.,
                    "{angle}"
                );
            }
        }
        let crossed = lines(&square(0., 100.), 139.);
        let (a, b) = crossed[crossed.len() / 2];
        assert!(((b - a).x * (b - a).y) > 0., "second pass is perpendicular");
    }

    #[test]
    fn clips_curved_outlines_and_holes() {
        // Circle of radius 50 around (50, 50) from four cubics.
        let k = 50. * 0.5523;
        let c = |x: f32, y: f32| V::new(50. + x, 50. + y);
        let circle = vec![
            Op::Move(c(50., 0.)),
            Op::Cubic(c(50., k), c(k, 50.), c(0., 50.)),
            Op::Cubic(c(-k, 50.), c(-50., k), c(-50., 0.)),
            Op::Cubic(c(-50., -k), c(-k, -50.), c(0., -50.)),
            Op::Cubic(c(k, -50.), c(50., -k), c(50., 0.)),
            Op::Close,
        ];
        let found = lines(&circle, 49.);
        assert!(!found.is_empty());
        for (a, b) in found {
            for p in [a, b] {
                assert!((p - c(0., 0.)).length() < 51.5, "{p:?}");
            }
        }

        let mut ring = square(0., 100.);
        ring.extend(square(30., 70.));
        for (a, b) in lines(&ring, 49.) {
            let mid = (a + b) * 0.5;
            let inside = |v: f32| (31.0..69.0).contains(&v);
            assert!(!(inside(mid.x) && inside(mid.y)), "{mid:?} in hole");
        }
    }

    #[test]
    fn degenerate_and_huge_outlines_are_bounded() {
        let mut budget = 10;
        let nan = [
            Op::Move(V::new(f32::NAN, 0.)),
            Op::Line(V::new(1., 1.)),
            Op::Line(V::new(0., 1.)),
        ];
        assert!(pattern(&shape(FillStyle::Hachure), &nan, &mut budget).is_none());
        let line = [Op::Move(V::new(0., 0.)), Op::Line(V::new(100., 100.))];
        assert!(pattern(&shape(FillStyle::Hachure), &line, &mut budget).is_none());
        assert_eq!(budget, 10);

        pattern(
            &shape(FillStyle::CrossHatch),
            &square(-1e30, 1e30),
            &mut budget,
        );
        assert_eq!(budget, 0);
        assert!(pattern(&shape(FillStyle::Hachure), &square(0., 100.), &mut budget).is_none());

        let mut zigzag = vec![Op::Move(V::new(0., 0.))];
        zigzag.extend((0..20_000).map(|i| Op::Line(V::new(i as f32, (i % 2) as f32 * 1e6))));
        let mut budget = usize::MAX;
        assert!(pattern(&shape(FillStyle::Hachure), &zigzag, &mut budget).is_none());
    }
}
