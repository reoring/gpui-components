//! The desktop scene and the static preview share the same card anchors, routes and arrows.
use super::{Item, Rect};
use crate::Vec2 as V;

pub fn origin(r: Rect) -> V {
    V::new(r.x as f32, r.y as f32)
}
pub fn size_of(r: Rect) -> V {
    V::new(r.width as f32, r.height as f32)
}

#[derive(Debug, Clone, Copy)]
pub struct SceneBounds {
    pub min: V,
    pub max: V,
}

impl SceneBounds {
    pub fn for_cards(cards: &[Rect]) -> Option<Self> {
        let first = *cards.first()?;
        let mut bounds = Self {
            min: origin(first),
            max: origin(first) + size_of(first),
        };
        for &card in &cards[1..] {
            bounds.include(origin(card));
            bounds.include(origin(card) + size_of(card));
        }
        Some(bounds)
    }

    pub fn include(&mut self, p: V) {
        self.min.x = self.min.x.min(p.x);
        self.min.y = self.min.y.min(p.y);
        self.max.x = self.max.x.max(p.x);
        self.max.y = self.max.y.max(p.y);
    }
}

fn anchor(rect: Rect, side: &str, towards: V) -> (V, V) {
    let half = size_of(rect) * 0.5;
    let normal = match side {
        "top" => V::new(0., -1.),
        "bottom" => V::new(0., 1.),
        "left" => V::new(-1., 0.),
        "right" => V::new(1., 0.),
        _ if towards.y.abs() > towards.x.abs() => V::new(0., towards.y.signum()),
        _ => V::new(towards.x.signum(), 0.),
    };
    (
        origin(rect) + half + V::new(normal.x * half.x, normal.y * half.y),
        normal,
    )
}

pub const ARROW_LENGTH: f32 = 12.;

#[derive(Clone, Copy)]
pub struct Curve {
    pub points: [V; 4],
    arrows: [bool; 2],
}

impl Curve {
    pub fn new(from: Rect, to: Rect, edge: &Item) -> Self {
        let delta = (origin(to) + size_of(to) * 0.5) - (origin(from) + size_of(from) * 0.5);
        let (start, outward) = anchor(from, edge.text("fromSide"), delta);
        let (end, inward) = anchor(
            to,
            edge.text("toSide"),
            if delta == V::ZERO {
                V::new(0., -1.)
            } else {
                delta * -1.
            },
        );
        let length = ((end - start).length() * 0.45).clamp(24., 180.);
        let mut points = [start, start + outward * length, end + inward * length, end];
        if start == end && outward == inward {
            let tangent = V::new(outward.y, -outward.x) * 44.;
            points[1] = start + outward * 80. + tangent;
            points[2] = end + inward * 80. - tangent;
        }
        Self {
            points,
            arrows: [
                edge.text("fromEnd") == "arrow",
                edge.text("toEnd") != "none",
            ],
        }
    }

    pub fn at(&self, t: f32) -> V {
        let [a, b, c, d] = self.points;
        let u = 1. - t;
        a * (u * u * u) + b * (3. * u * u * t) + c * (3. * u * t * t) + d * (t * t * t)
    }

    pub fn arrowheads(&self, length: f32) -> impl Iterator<Item = [V; 3]> + '_ {
        let [a, b, c, d] = self.points;
        [(a, b), (d, c)]
            .into_iter()
            .zip(self.arrows)
            .filter_map(move |((tip, control), show)| {
                if !show {
                    return None;
                }
                let dir = control - tip;
                let along = dir * (length / dir.length().max(f32::EPSILON));
                let wing = V::new(along.y, -along.x) * 0.58;
                Some([tip + along + wing, tip, tip + along - wing])
            })
    }

    pub fn hit(&self, p: V, tolerance: f32) -> bool {
        let mut previous = self.points[0];
        for i in 1..=24 {
            let next = self.at(i as f32 / 24.);
            let (d, offset) = (next - previous, p - previous);
            let t = ((offset.x * d.x + offset.y * d.y) / (d.x * d.x + d.y * d.y).max(f32::EPSILON))
                .clamp(0., 1.);
            if (offset - d * t).length() <= tolerance {
                return true;
            }
            previous = next;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Canvas;

    #[test]
    fn explicit_sides_default_arrows_and_hit_testing_agree() {
        let board = Canvas::parse(r#"{"nodes":[{"id":"a","type":"text","x":-50,"y":0,"width":100,"height":60,"text":"a"},{"id":"b","type":"group","x":100,"y":100,"width":80,"height":50}],"edges":[{"id":"e","fromNode":"a","toNode":"b","fromSide":"bottom","toSide":"left"}]}"#).unwrap();
        let curve = Curve::new(board.rects()[0], board.rects()[1], &board.edges()[0]);
        assert_eq!(curve.points[0], V::new(0., 60.));
        assert_eq!(curve.points[3], V::new(100., 125.));
        assert_eq!(curve.arrowheads(10.).next().unwrap()[1], curve.points[3]);
        assert!(curve.hit(curve.at(0.5), 3.));
        assert!(!curve.hit(V::new(50., 250.), 3.));
    }
}
