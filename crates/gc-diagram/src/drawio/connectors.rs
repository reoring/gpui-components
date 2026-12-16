//! Edges can be attached to cells or free-standing, including inside groups.

use std::fmt::Write;

use super::{Cell, Index, Page, Point, Rect, Style};

impl Point {
    fn distance(self, other: Point) -> f64 {
        (other.x - self.x).hypot(other.y - self.y)
    }

    fn towards(self, other: Point, distance: f64) -> Self {
        let t = distance / self.distance(other).max(f64::EPSILON);
        Self {
            x: self.x + t * (other.x - self.x),
            y: self.y + t * (other.y - self.y),
        }
    }
}

// Without explicit entry/exit coordinates the edge meets the perimeter, not
// the center. Intersect in the cell's unrotated frame, then rotate back.
fn perimeter(cell: &Cell, towards: Point) -> Point {
    let rect = cell.frame;
    let c = rect.center();
    let p = towards.rotate(c, -cell.angle);
    let (dx, dy) = (p.x - c.x, p.y - c.y);
    let (u, v) = (2. * dx.abs() / rect.w, 2. * dy.abs() / rect.h);
    let scale = match cell.style.get("shape") {
        "ellipse" | "doubleEllipse" => u.hypot(v),
        "rhombus" | "diamond" | "mxgraph.flowchart.decision" => u + v,
        _ => u.max(v),
    };
    if !scale.is_finite() || scale == 0. {
        return c;
    }
    Point {
        x: c.x + dx / scale,
        y: c.y + dy / scale,
    }
    .rotate(c, cell.angle)
}

fn pin(cell: &Cell, style: &Style, start: bool) -> Option<Point> {
    let (x, y, dx, dy) = if start {
        ("exitX", "exitY", "exitDx", "exitDy")
    } else {
        ("entryX", "entryY", "entryDx", "entryDy")
    };
    let mut u = style.num(x, 0.5)?;
    let mut v = style.num(y, 0.5)?;
    if cell.style.on("flipH") {
        u = 1. - u;
    }
    if cell.style.on("flipV") {
        v = 1. - v;
    }
    let mut p = cell.frame.at(u, v);
    p.x += style.num(dx, 0.)?;
    p.y += style.num(dy, 0.)?;
    Some(p.rotate(cell.frame.center(), cell.angle))
}

/// Free terminals with clearance in both axes need only one turn. mxGraph
/// prefers the horizontal exit and vertical entry in that case. Otherwise
/// place the trunk in the gap between the *faces*, not the two centres.
fn orthogonal(points: &mut Vec<Point>, source: &Cell, target: &Cell, style: &Style) -> Option<()> {
    let (s, t) = (source.frame, target.frame);
    let (a, b) = (s.center(), t.center());
    let clearance = |start| {
        let key = if start {
            "sourceJettySize"
        } else {
            "targetJettySize"
        };
        let jetty = style
            .0
            .get(key)
            .or_else(|| style.0.get("jettySize"))
            .copied();
        if jetty == Some("auto") {
            let (arrow, size) = if start {
                ("startArrow", "startSize")
            } else {
                ("endArrow", "endSize")
            };
            let n = if matches!(style.get(arrow), "" | "none") {
                0.
            } else {
                style.num(size, 6.)?
            };
            Some(10. * (1. + (n / 10.).ceil()).max(2.))
        } else {
            Some(super::number(jetty, 10.)?.max(0.))
        }
    };
    let margin = clearance(true)? + clearance(false)?;
    let dx = (b.x - a.x).abs() - (s.w + t.w) / 2.;
    let dy = (b.y - a.y).abs() - (s.h + t.h) / 2.;
    if dx > margin && dy > margin {
        points.push(Point { x: b.x, y: a.y });
    } else if dy > margin || (dx <= margin && dy > dx) {
        let y = (a.y + b.y) / 2. + (b.y - a.y).signum() * (s.h - t.h) / 4.;
        points.extend([Point { x: a.x, y }, Point { x: b.x, y }]);
    } else {
        let x = (a.x + b.x) / 2. + (b.x - a.x).signum() * (s.w - t.w) / 4.;
        points.extend([Point { x, y: a.y }, Point { x, y: b.y }]);
    }
    Some(())
}

/// An edge incident on a hidden layer is itself hidden. Invalid references
/// abort the page instead of fabricating a connection at the origin.
pub(super) fn route(edge: &Cell, cells: &[Cell], ids: &Index) -> Option<Option<Vec<Point>>> {
    let mut from = None;
    let mut to = None;
    let mut points = Vec::with_capacity(4);
    points.push(Point::default());
    if let Some(geom) = edge.geom {
        for child in geom.children().filter(|n| n.is_element()) {
            match (child.tag_name().name(), child.attribute("as")) {
                ("mxPoint", Some("sourcePoint")) => {
                    from = Some(Point::read(child)?.translated(edge.frame.pos))
                }
                ("mxPoint", Some("targetPoint")) => {
                    to = Some(Point::read(child)?.translated(edge.frame.pos))
                }
                ("Array", Some("points")) => {
                    for p in child.children().filter(|n| n.has_tag_name("mxPoint")) {
                        if points.len() > 512 {
                            return None;
                        }
                        points.push(Point::read(p)?.translated(edge.frame.pos));
                    }
                }
                _ => {}
            }
        }
    }
    let s = &edge.style;
    let mut source = None;
    let mut target = None;
    for (key, p, terminal, start) in [
        ("source", &mut from, &mut source, true),
        ("target", &mut to, &mut target, false),
    ] {
        if let Some(id) = edge.node.attribute(key) {
            let cell = &cells[*ids.get(id)?];
            if !cell.visible {
                return Some(None);
            }
            if cell.edge || cell.geom.is_none() {
                return None;
            }
            let fixed = if start {
                s.0.contains_key("exitX") || s.0.contains_key("exitY")
            } else {
                s.0.contains_key("entryX") || s.0.contains_key("entryY")
            };
            *p = Some(if fixed {
                pin(cell, s, start)?
            } else {
                *terminal = Some(cell);
                cell.frame.center()
            });
        }
    }
    let (a, b) = (from?, to?);
    points[0] = a;
    if points.len() == 1 {
        if a == b {
            let rect = source.or(target)?.frame;
            let x = rect.pos.x + rect.w + 24.;
            let y = rect.pos.y - 24.;
            points.extend([Point { x, y: a.y }, Point { x, y }, Point { x: b.x, y }]);
        } else if s.get("edgeStyle") == "orthogonalEdgeStyle"
            && a.x != b.x
            && a.y != b.y
            && let (Some(source), Some(target)) = (source, target)
        {
            orthogonal(&mut points, source, target, s)?;
        } else if matches!(
            s.get("edgeStyle"),
            "orthogonalEdgeStyle"
                | "elbowEdgeStyle"
                | "entityRelationEdgeStyle"
                | "segmentEdgeStyle"
        ) && a.x != b.x
            && a.y != b.y
        {
            if s.get("elbow") == "vertical" || (a.x - b.x).abs() < (a.y - b.y).abs() {
                let y = (a.y + b.y) / 2.;
                points.extend([Point { x: a.x, y }, Point { x: b.x, y }]);
            } else {
                let x = (a.x + b.x) / 2.;
                points.extend([Point { x, y: a.y }, Point { x, y: b.y }]);
            }
        }
    }
    points.push(b);
    points.dedup();
    if points.len() < 2 {
        return None;
    }
    let last = points.len() - 1;
    if let Some(cell) = source {
        points[0] = perimeter(cell, points[1]);
    }
    if let Some(cell) = target {
        points[last] = perimeter(cell, points[last - 1]);
    }
    points.dedup();
    (points.len() >= 2).then_some(Some(points))
}

/// Construct a marker in local coordinates, with the axis pointing towards the
/// terminal. The shaft stops at its base so hollow and thin heads stay clean.
struct Marker<'a> {
    kind: &'a str,
    length: f64,
    half: f64,
    inset: f64,
    trim: f64,
    filled: bool,
}

impl<'a> Marker<'a> {
    fn new(style: &Style<'a>, start: bool, available: f64) -> Option<Self> {
        let (kind, size, fill) = if start {
            (style.get("startArrow"), "startSize", "startFill")
        } else {
            (style.get("endArrow"), "endSize", "endFill")
        };
        let kind = if kind.is_empty() && start {
            "none"
        } else {
            kind
        };
        let width = style.stroke_width()?;
        let thin = kind.ends_with("Thin");
        let length = (style.num(size, 6.)? + width).clamp(0., 64.).min(available);
        let half = length
            / if kind == "diamondThin" {
                3.4
            } else if thin {
                3.
            } else {
                2.
            };
        let inset = match kind {
            "none" | "oval" => 0.,
            "diamond" => width * std::f64::consts::FRAC_1_SQRT_2,
            "diamondThin" => width * 0.9862,
            _ => width * 1.118,
        };
        let trim = match kind {
            "none" => 0.,
            "oval" => half,
            "open" | "openThin" => inset * 2.,
            "block" | "blockThin" | "diamond" | "diamondThin" => length + inset,
            _ => length * 0.75 + inset,
        }
        .min(available);
        Some(Self {
            kind,
            length,
            half,
            inset,
            trim,
            filled: style.get(fill) != "0" && !kind.starts_with("open"),
        })
    }
}

impl Page {
    pub(super) fn connector(&mut self, cell: &Cell, path: &[Point]) -> Option<()> {
        let s = &cell.style;
        for &p in path {
            self.include(p)?;
        }
        let last = path.len() - 1;
        let start = Marker::new(s, true, path[0].distance(path[1]))?;
        let end = Marker::new(s, false, path[last].distance(path[last - 1]))?;
        let clearance = if last == 1 && start.trim + end.trim > path[0].distance(path[1]) {
            path[0].distance(path[1]) / (start.trim + end.trim)
        } else {
            1.
        };
        let a = path[0].towards(path[1], start.trim * clearance);
        let b = path[last].towards(path[last - 1], end.trim * clearance);
        let out = &mut self.body;
        write!(out, r#"<path fill="none" d="M{} {}"#, a.x, a.y).ok()?;
        for i in 1..last {
            let prev = if i == 1 { a } else { path[i - 1] };
            let p = path[i];
            let next = if i + 1 == last { b } else { path[i + 1] };
            if s.on("curved") || s.on("rounded") {
                let radius = if s.on("curved") { f64::INFINITY } else { 10. };
                let a = p.towards(prev, (p.distance(prev) * 0.5).min(radius));
                let b = p.towards(next, (p.distance(next) * 0.5).min(radius));
                write!(out, " L{} {} Q{} {} {} {}", a.x, a.y, p.x, p.y, b.x, b.y).ok()?;
            } else {
                write!(out, " L{} {}", p.x, p.y).ok()?;
            }
        }
        write!(out, " L{} {}\"", b.x, b.y).ok()?;
        s.stroke(out)?;
        out.push_str("/>");
        self.arrow(s, path[0], path[1], start)?;
        self.arrow(s, path[last], path[last - 1], end)
    }

    fn arrow(&mut self, style: &Style, tip: Point, prev: Point, marker: Marker) -> Option<()> {
        let Marker {
            kind,
            length: size,
            half,
            inset,
            filled,
            ..
        } = marker;
        if kind == "none" || size == 0. {
            return Some(());
        }
        let width = style.stroke_width()?;
        let tip = tip.towards(prev, inset);
        let angle = (tip.y - prev.y).atan2(tip.x - prev.x).to_degrees();
        let color = style.paint("strokeColor", "currentColor")?;
        let fill = if filled { color } else { "none" };
        let alpha = style.stroke_alpha()?;
        self.include(Point {
            x: tip.x - half,
            y: tip.y - half,
        })?;
        self.include(Point {
            x: tip.x + half,
            y: tip.y + half,
        })?;
        let out = &mut self.body;
        write!(out, r#"<g transform="translate({} {}) rotate({angle})" stroke="{color}" stroke-width="{width}" stroke-linejoin="miter" fill="{fill}" stroke-opacity="{alpha}" fill-opacity="{alpha}">"#, tip.x, tip.y).ok()?;
        match kind {
            "oval" => write!(out, r#"<circle r="{half}"/>"#),
            "diamond" | "diamondThin" => write!(
                out,
                r#"<path d="M0 0 L-{} {half} -{size} 0 -{} -{half}Z"/>"#,
                size / 2.,
                size / 2.
            ),
            "open" | "openThin" => {
                write!(out, r#"<path d="M-{size} {half} L0 0 -{size} -{half}"/>"#)
            }
            "block" | "blockThin" => {
                write!(out, r#"<path d="M0 0 L-{size} {half} -{size} -{half}Z"/>"#)
            }
            _ => write!(
                out,
                r#"<path d="M0 0 L-{size} {half} -{} 0 -{size} -{half}Z"/>"#,
                size * 0.75
            ),
        }
        .ok()?;
        out.push_str("</g>");
        Some(())
    }

    pub(super) fn edge_label(&mut self, cell: &Cell, path: &[Point]) -> Option<()> {
        if cell.value.is_empty() {
            return Some(());
        }
        let pos = if let Some(g) = cell.geom {
            Point::read(g)?
        } else {
            Point::default()
        };
        // Relative edge x spans -1 (source) to 1 (target); y is a normal offset.
        let mut left = path.windows(2).map(|p| p[0].distance(p[1])).sum::<f64>()
            * ((pos.x + 1.) / 2.).clamp(0., 1.);
        let mut anchor = *path.last()?;
        for pair in path.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let length = a.distance(b);
            if left <= length {
                anchor = a.towards(b, left);
                anchor.x += (b.y - a.y) / length * pos.y;
                anchor.y -= (b.x - a.x) / length * pos.y;
                break;
            }
            left -= length;
        }
        self.label(
            cell,
            Rect {
                pos: anchor,
                ..Rect::default()
            },
            anchor,
            true,
        )
    }
}
