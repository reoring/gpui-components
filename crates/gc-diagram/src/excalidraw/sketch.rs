//! Drawing-space paths shared by the desktop editor and the offline SVG renderer.
//! Randomness belongs to an element, never to the viewport or the order it paints in.

use super::{freehand, hatch};
use gc_diagram_model::{
    Vec2 as V,
    excalidraw::{FillStyle, Kind, Shape},
};

/// Total number of hatch segments allowed per scene, shared by all shapes.
pub const HATCH_BUDGET: usize = 32_768;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Op {
    Move(V),
    Line(V),
    Cubic(V, V, V),
    Close,
}

#[derive(Debug, PartialEq)]
pub struct Layer {
    pub ops: Vec<Op>,
    pub color: u32,
    /// Zero means a closed silhouette. Open strokes always have positive width.
    pub width: f32,
    pub dash: Option<[f32; 2]>,
}

pub(super) struct Pen {
    seed: u32,
    pub(super) roughness: f32,
}

impl Pen {
    pub(super) fn new(seed: u32, roughness: f32) -> Self {
        Self {
            seed: seed.max(1),
            roughness,
        }
    }

    // Rough.js uses the low 31 bits of the product, not a prime modulus.
    pub(super) fn next(&mut self) -> f64 {
        self.seed = self.seed.wrapping_mul(48271) & 0x7fff_ffff;
        self.seed as f64 / 2147483648.
    }

    fn offset(&mut self, span: f32) -> f32 {
        (self.next() as f32 * 2. - 1.) * span * self.roughness
    }

    fn noise(&mut self, span: f32) -> V {
        V::new(self.offset(span), self.offset(span))
    }

    pub(super) fn line(&mut self, ops: &mut Vec<Op>, a: V, b: V, double: bool) {
        let delta = b - a;
        let length = delta.length();
        if length < f32::EPSILON {
            return;
        }
        if self.roughness == 0. {
            ops.extend([Op::Move(a), Op::Line(b)]);
            return;
        }
        let gain = if length < 200. {
            1.
        } else {
            (1.233334 - length * 0.0016668).max(0.4)
        };
        let span = (length * 0.1).min(2.) * gain;
        for pass in 0..=usize::from(double) {
            let along = delta * (0.2 + self.next() as f32 * 0.2);
            let bow = V::new(
                self.offset(delta.y * gain * 0.01),
                self.offset(-delta.x * gain * 0.01),
            );
            let amplitude = if pass == 0 { span } else { span * 0.5 };
            let loosen = self.roughness >= 2.;
            let start = if loosen { a + self.noise(amplitude) } else { a };
            let c1 = a + along + bow + self.noise(amplitude);
            let c2 = a + along * 2. + bow + self.noise(amplitude);
            let end = if loosen { b + self.noise(amplitude) } else { b };
            ops.extend([Op::Move(start), Op::Cubic(c1, c2, end)]);
        }
    }

    fn trace(&mut self, outline: &[Op], double: bool) -> Vec<Op> {
        let mut ops = Vec::with_capacity(outline.len() * if double { 4 } else { 2 });
        let mut first = V::ZERO;
        let mut current = V::ZERO;
        for &op in outline {
            match op {
                Op::Move(p) => {
                    first = p;
                    current = p;
                }
                Op::Line(p) => {
                    self.line(&mut ops, current, p, double);
                    current = p;
                }
                Op::Cubic(a, b, p) => {
                    let jitter = 2.;
                    for i in 0..=usize::from(double) {
                        let span = jitter * if i == 0 { 1. } else { 1.15 };
                        ops.push(Op::Move(current));
                        ops.push(Op::Cubic(a + self.noise(span), b + self.noise(span), p));
                    }
                    current = p;
                }
                Op::Close => self.line(&mut ops, current, first, double),
            }
        }
        ops
    }
}

fn polygon(vertices: [V; 4], inset: V, diamond: bool) -> Vec<Op> {
    let mut ops = Vec::with_capacity(10);
    let along = |d: V| {
        V::new(
            d.x.signum() * inset.x.min(d.x.abs() * 0.5),
            d.y.signum() * inset.y.min(d.y.abs() * 0.5),
        )
    };
    let first = vertices[0] + along(vertices[1] - vertices[0]);
    ops.push(Op::Move(first));
    for i in 1..=4 {
        let corner = vertices[i % 4];
        let a = along(vertices[i - 1] - corner);
        let b = along(vertices[(i + 1) % 4] - corner);
        ops.push(Op::Line(corner + a));
        if inset != V::ZERO {
            // Diamonds use repeated corner controls. Rectangles use quadratic corners.
            let k = if diamond { 0. } else { 1. / 3. };
            ops.push(Op::Cubic(corner + a * k, corner + b * k, corner + b));
        }
    }
    ops.push(Op::Close);
    ops
}

fn ellipse(half: V, pen: &mut Pen, ops: &mut Vec<Op>, spread: f32) {
    // Periodic spline: derive the number of samples from the radii and cap it
    // independently of zoom and the maximum coordinate accepted in a scene.
    let steps = ((half.length() * std::f32::consts::FRAC_1_SQRT_2 * std::f32::consts::TAU / 200.)
        .sqrt()
        * 9.)
        .ceil()
        .clamp(9., 48.) as usize;
    let delta = std::f32::consts::TAU / steps as f32;
    let angle = -std::f32::consts::FRAC_PI_2 + pen.offset(0.5);
    let mut pts = [V::ZERO; 48];
    for (i, p) in pts[..steps].iter_mut().enumerate() {
        let (sin, cos) = (angle + delta * i as f32).sin_cos();
        *p = half + V::new(half.x * cos, half.y * sin) + pen.noise(spread);
    }
    ops.push(Op::Move(pts[0]));
    for i in 0..steps {
        let start = pts[i];
        let end = pts[(i + 1) % steps];
        let c1 = start + (end - pts[(i + steps - 1) % steps]) * (1. / 6.);
        let c2 = end + (start - pts[(i + 2) % steps]) * (1. / 6.);
        ops.push(Op::Cubic(c1, c2, end));
    }
    ops.push(Op::Close);
}

fn boundary(shape: &Shape, size: V) -> Vec<Op> {
    let radius = |n: f32| {
        if shape.rounded {
            (n * 0.25).min(shape.radius.unwrap_or(f32::MAX))
        } else {
            0.
        }
    };
    let half = size * 0.5;
    match shape.kind {
        Kind::Rectangle => {
            let r = radius(size.x.min(size.y));
            polygon(
                [V::ZERO, V::new(size.x, 0.), size, V::new(0., size.y)],
                V::new(r, r),
                false,
            )
        }
        Kind::Diamond => polygon(
            [
                V::new(half.x, 0.),
                V::new(size.x, half.y),
                V::new(half.x, size.y),
                V::new(0., half.y),
            ],
            V::new(radius(half.x), radius(half.y)),
            true,
        ),
        Kind::Ellipse => {
            let mut ops = Vec::new();
            ellipse(half, &mut Pen::new(1, 0.), &mut ops, 0.);
            ops
        }
        Kind::Line | Kind::Arrow | Kind::Freedraw => {
            let points = shape.points();
            let mut ops = Vec::with_capacity(points.len() + 1);
            ops.push(Op::Move(points[0]));
            for (i, &p) in points[1..].iter().enumerate() {
                if shape.curved() {
                    let [_, c1, c2, end] = shape.cubic(i);
                    ops.push(Op::Cubic(c1, c2, end));
                } else {
                    ops.push(Op::Line(p));
                }
            }
            if shape.has_interior() && shape.fill & 255 != 0 {
                ops.push(Op::Close);
            }
            ops
        }
        Kind::Text => unreachable!("text is shaped separately"),
    }
}

/// Generate paths in shape-local coordinates, in paint order. Start each
/// scene with [`HATCH_BUDGET`] and pass the remaining budget to each call.
pub fn layers(shape: &Shape, budget: &mut usize) -> Vec<Layer> {
    if shape.kind == Kind::Text || shape.opacity == 0. {
        return Vec::new();
    }
    let ink = shape.width > 0. && shape.stroke & 255 != 0;
    let fill = shape.has_interior() && shape.fill & 255 != 0;
    if !ink && !fill {
        return Vec::new();
    }
    let mut result = Vec::with_capacity(
        usize::from(fill) + usize::from(ink) + usize::from(shape.heads.contains(&true)),
    );
    let size = shape.rect().size();
    let short = size.x.min(size.y);
    let long = size.x.max(size.y);
    let mut roughness = shape.roughness;
    let rounded = shape.rounded && shape.kind != Kind::Ellipse;
    if (long < 50. || (short < 20. && !shape.kind.is_path())) && !(short >= 15. && rounded) {
        roughness = (roughness / if long < 10. { 3. } else { 2. }).min(2.5);
    }
    let mut pen = Pen::new(shape.seed, roughness);
    let mut outline = if (shape.kind == Kind::Freedraw
        || (shape.kind == Kind::Ellipse && roughness > 0.))
        && !fill
    {
        Vec::new()
    } else {
        boundary(shape, size)
    };
    let double = shape.dash.is_none() && roughness > 0.;
    // The outline advances the seed before hatch placement, even though the
    // fill must paint first. Generate the stroke before consuming the boundary.
    let traced = if !ink || shape.kind == Kind::Freedraw || roughness == 0. || shape.curved() {
        None
    } else if shape.kind == Kind::Ellipse {
        let mut ops = Vec::new();
        ellipse(size * 0.5, &mut pen, &mut ops, 1.);
        if double {
            ellipse(size * 0.5, &mut pen, &mut ops, 1.5);
        }
        Some(ops)
    } else {
        Some(pen.trace(&outline, double))
    };
    if fill {
        match shape.fill_style {
            FillStyle::Solid => result.push(Layer {
                ops: if traced.is_some() || !ink || shape.kind == Kind::Freedraw {
                    std::mem::take(&mut outline)
                } else {
                    outline.clone()
                },
                color: shape.fill,
                width: 0.,
                dash: None,
            }),
            _ => {
                if let Some(layer) = hatch::pattern(shape, &outline, &mut pen, budget) {
                    result.push(layer);
                }
            }
        }
    }
    if !ink {
        return result;
    }
    if shape.kind == Kind::Freedraw {
        result.push(freehand::stroke(shape));
        return result;
    }
    let width = shape.width + if shape.dash.is_some() { 0.5 } else { 0. };
    let ops = if let Some(ops) = traced {
        ops
    } else if shape.curved() && roughness > 0. {
        // Keep the entire spline in one subpath, otherwise each dash train
        // restarts at every bend. A second pass is only for solid strokes.
        if double {
            outline.extend_from_within(..);
        }
        for op in &mut outline {
            if let Op::Cubic(a, b, _) = op {
                *a += pen.noise(1.2);
                *b += pen.noise(1.2);
            }
        }
        outline
    } else {
        outline
    };
    result.push(Layer {
        ops,
        color: shape.stroke,
        width,
        dash: shape.dash,
    });
    let mut heads = Vec::new();
    for [a, b, c] in shape.arrowheads() {
        for wing in [a, c] {
            Pen::new(shape.seed, roughness.min(1.)).line(
                &mut heads,
                wing - shape.origin,
                b - shape.origin,
                double,
            );
        }
    }
    if !heads.is_empty() {
        result.push(Layer {
            ops: heads,
            color: shape.stroke,
            width,
            dash: None,
        });
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_diagram_model::excalidraw::Scene;

    #[test]
    fn rough_cards_keep_the_same_two_pass_outline_after_translation() {
        let mut shape = Shape::new(Kind::Rectangle, V::ZERO);
        shape.draw_to(V::ZERO, V::new(200., 100.)).unwrap();
        shape.seed = 408058564;
        let ink = |s: &Shape| layers(s, &mut 0).remove(0).ops;
        let before = ink(&shape);
        assert_eq!(
            before
                .iter()
                .filter(|op| matches!(op, Op::Cubic(..)))
                .count(),
            16
        );
        shape.origin = V::new(302., -118.);
        assert_eq!(ink(&shape), before);
        shape.seed += 1;
        assert_ne!(ink(&shape), before);
        shape.roughness = 0.;
        assert_eq!(
            ink(&shape)
                .iter()
                .filter(|op| matches!(op, Op::Cubic(..)))
                .count(),
            4
        );
    }

    #[test]
    fn a_palette_fill_never_closes_an_open_return_arrow_or_pen_stroke() {
        let scene = Scene::parse(r##"{"elements":[{"type":"arrow","x":0,"y":0,"roundness":{"type":2},"points":[[0,0],[0,104],[-306,104],[-303,-51]],"roughness":1,"strokeStyle":"dashed","backgroundColor":"#b2f2bb","fillStyle":"cross-hatch"},{"type":"freedraw","x":0,"y":0,"points":[[0,0],[12,2],[48,0]],"strokeStyle":"dashed","backgroundColor":"#b2f2bb"}]}"##).unwrap();
        let arrow = layers(&scene.shapes()[0], &mut 500);
        assert!(
            arrow
                .iter()
                .all(|layer| layer.width > 0. && layer.color == 0x1e1e1eff)
        );
        assert_eq!(arrow[0].dash, Some([8., 10.]));
        assert_eq!(arrow[1].dash, None);
        assert_eq!(
            arrow[0]
                .ops
                .iter()
                .filter(|op| matches!(op, Op::Cubic(..)))
                .count(),
            3
        );
        let pen = layers(&scene.shapes()[1], &mut 500);
        assert_eq!(pen.len(), 1);
        assert_eq!(pen[0].color, 0x1e1e1eff);
        assert_eq!(pen[0].width, 0.);
        assert!(pen[0].dash.is_none());
    }
}
