//! SVG from graphlay's routed geometry. Only escaped label text and parsed colours/numbers
//! reach the SVG; DOT attributes such as URL, image, id and fontname never become markup.

use std::borrow::Cow;
use std::fmt::Write;

use graphlay::{Placement, Point, Rect, Size};
use graphviz_pure_core::{GraphKind, TextJustify, resolve_color_with_scheme};

use super::super::{MAX_NATURAL, MAX_SVG_BYTES, MERMAID_FONTS, escape};
use super::{Diagram, Dot, Label, attr, number};

pub(super) fn svg(dot: &Dot, d: &Diagram<'_>) -> Option<String> {
    let mut bounds = d.layout.bounds;
    for (label, route) in d.edges.iter().zip(&d.layout.edges) {
        if !label.text.lines.is_empty() {
            let size = Size::new(label.text.width + 10.0, label.text.height + 4.0);
            bounds = bounds.union(Rect::from_center(route.label_anchor?, size));
        }
    }
    let title = &d.title;
    let title_y = if attr(title.attrs, "labelloc") == "t" {
        bounds.min.y - title.text.height / 2.0 - 12.0
    } else {
        bounds.max.y + title.text.height / 2.0 + 12.0
    };
    let title_at = Point::new(bounds.center().x, title_y);
    if !title.text.lines.is_empty() {
        bounds = bounds.union(Rect::from_center(
            title_at,
            Size::new(title.text.width, title.text.height),
        ));
    }
    let (x, y) = (bounds.min.x - 14.0, bounds.min.y - 14.0);
    let (w, h) = (
        (bounds.width() + 28.0).ceil(),
        (bounds.height() + 28.0).ceil(),
    );
    if ![w, h]
        .iter()
        .all(|n| (1.0..=f64::from(MAX_NATURAL)).contains(n))
    {
        return None;
    }
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{x:.2} {y:.2} {w} {h}" font-family="{MERMAID_FONTS}" stroke-linejoin="round">"#
    );
    if title.attrs.contains_key("bgcolor") {
        let fill = title.color("bgcolor", "none");
        let _ = write!(
            out,
            r#"<rect x="{x:.2}" y="{y:.2}" width="{w}" height="{h}" fill="{fill}"/>"#
        );
    }
    title.draw_text(&mut out, title_at);

    // A cluster's interior is behind its descendants and crossing edges. The leaf nodes
    // and edge labels then paint over those lines rather than having lines through text.
    let nodes = || d.nodes.iter().zip(&d.layout.nodes);
    for (label, place) in nodes().skip(dot.nodes.len()) {
        label.draw_node(&mut out, place, true);
        if out.len() > MAX_SVG_BYTES {
            return None;
        }
    }
    for ((e, label), route) in dot.edges.iter().zip(&d.edges).zip(&d.layout.edges) {
        let tip = |i: usize, p: Point| d.nodes[i].border(&d.layout.nodes[i], p);
        let points = &route.points;
        let tail = tip(e.tail.0 as usize, *points.first()?);
        let head = tip(e.head.0 as usize, *points.last()?);
        label.draw_edge(
            &mut out,
            points,
            tail,
            head,
            dot.kind == GraphKind::Directed,
        )?;
        if out.len() > MAX_SVG_BYTES {
            return None;
        }
    }
    for (label, place) in nodes().take(dot.nodes.len()) {
        label.draw_node(&mut out, place, false);
        if out.len() > MAX_SVG_BYTES {
            return None;
        }
    }
    for (label, route) in d.edges.iter().zip(&d.layout.edges) {
        if !label.text.lines.is_empty() && !label.style("invis") {
            let at = route.label_anchor?;
            let w = label.text.width + 10.0;
            let h = label.text.height + 4.0;
            let _ = write!(
                out,
                r#"<rect x="{:.2}" y="{:.2}" width="{w:.2}" height="{h:.2}" rx="4" fill="var(--paper)"/>"#,
                at.x - w / 2.0,
                at.y - h / 2.0
            );
            label.draw_text(&mut out, at);
            if out.len() > MAX_SVG_BYTES {
                return None;
            }
        }
    }
    out.push_str("</svg>");
    (out.len() <= MAX_SVG_BYTES).then_some(out)
}

impl Label<'_> {
    fn color<'a>(&self, key: &str, default: &'a str) -> Cow<'a, str> {
        let scheme = self.attrs.get("colorscheme").map(String::as_str);
        resolve_color_with_scheme(attr(self.attrs, key), scheme)
            .map_or(Cow::Borrowed(default), |c| Cow::Owned(c.to_svg_hex()))
    }

    fn stroke(&self, out: &mut String, color: &str) {
        let width = number(
            self.attrs,
            "penwidth",
            if self.style("bold") { 2.8 } else { 1.6 },
            0.0,
            12.0,
        );
        let _ = write!(out, r#" stroke="{color}" stroke-width="{width}""#);
        if self.style("dashed") {
            out.push_str(r#" stroke-dasharray="7 5""#);
        } else if self.style("dotted") {
            out.push_str(r#" stroke-dasharray="1 4" stroke-linecap="round""#);
        }
    }

    fn draw_text(&self, out: &mut String, at: Point) {
        if self.text.lines.is_empty() {
            return;
        }
        let color = self.color("fontcolor", "currentColor");
        let size = self.text.font_size;
        let mut top = at.y - self.text.height / 2.0;
        for line in &self.text.lines {
            let (x, anchor) = match line.justify {
                TextJustify::Center => (at.x, "middle"),
                TextJustify::Left => (at.x - self.text.width / 2.0, "start"),
                TextJustify::Right => (at.x + self.text.width / 2.0, "end"),
            };
            let y = top + line.height / 2.0 + size * 0.35;
            let _ = write!(
                out,
                r#"<text x="{x:.2}" y="{y:.2}" text-anchor="{anchor}" font-size="{size}" fill="{color}" xml:space="preserve">{}</text>"#,
                escape(&line.text)
            );
            top += line.height;
        }
    }

    fn draw_node(&self, out: &mut String, place: &Placement, cluster: bool) {
        if self.style("invis") {
            return;
        }
        let (w, h) = (place.size.width, place.size.height);
        let (a, b) = (w / 2.0, h / 2.0);
        let (x, y) = (place.center.x - a, place.center.y - b);
        let shape = if cluster { "box" } else { self.shape() };
        let mut center = place.center;
        if cluster {
            center.y = y + self.text.height / 2.0 + 8.0;
        }
        if !matches!(shape, "none" | "plain" | "plaintext") {
            let stroke = self.color(
                "color",
                if cluster {
                    "var(--border)"
                } else {
                    "var(--accent)"
                },
            );
            let default =
                if shape == "point" || (self.style("filled") && self.attrs.contains_key("color")) {
                    stroke.as_ref()
                } else if cluster {
                    "none"
                } else {
                    "var(--surface)"
                };
            let fill = self.color(
                if cluster && !self.attrs.contains_key("fillcolor") {
                    "bgcolor"
                } else {
                    "fillcolor"
                },
                default,
            );
            let _ = write!(
                out,
                r#"<g transform="translate({x:.2} {y:.2})" fill="{fill}""#
            );
            self.stroke(out, &stroke);
            out.push('>');
            match shape {
                "ellipse" | "point" | "circle" | "doublecircle" => {
                    let _ = write!(
                        out,
                        r#"<ellipse cx="{a:.2}" cy="{b:.2}" rx="{a:.2}" ry="{b:.2}"/>"#
                    );
                    if shape == "doublecircle" {
                        let _ = write!(
                            out,
                            r#"<circle cx="{a:.2}" cy="{b:.2}" r="{:.2}" fill="none"/>"#,
                            a - 4.0
                        );
                    }
                }
                "diamond" => {
                    let _ = write!(
                        out,
                        r#"<polygon points="{a:.2},0 {w:.2},{b:.2} {a:.2},{h:.2} 0,{b:.2}"/>"#
                    );
                }
                "hexagon" => {
                    let r = w - 12.0;
                    let _ = write!(
                        out,
                        r#"<polygon points="12,0 {r:.2},0 {w:.2},{b:.2} {r:.2},{h:.2} 12,{h:.2} 0,{b:.2}"/>"#
                    );
                }
                "cylinder" => {
                    let bottom = h - 7.0;
                    let _ = write!(
                        out,
                        r#"<path d="M0 7 A{a:.2} 7 0 0 1 {w:.2} 7 V{bottom:.2} A{a:.2} 7 0 0 1 0 {bottom:.2} Z M0 7 A{a:.2} 7 0 0 0 {w:.2} 7"/>"#
                    );
                    center.y += 3.0;
                }
                "note" => {
                    let r = w - 12.0;
                    let _ = write!(
                        out,
                        r#"<path d="M0 0 H{r:.2} L{w:.2} 12 V{h:.2} H0 Z M{r:.2} 0 V12 H{w:.2}"/>"#
                    );
                }
                _ => {
                    let radius = if self.style("rounded") { 9 } else { 0 };
                    let _ = write!(
                        out,
                        r#"<rect width="{w:.2}" height="{h:.2}" rx="{radius}"/>"#
                    );
                }
            }
            out.push_str("</g>");
        }
        if shape != "point" {
            self.draw_text(out, center);
        }
    }

    /// graphlay clips to ellipses and boxes. Intersect a box port's ray with the sloping
    /// sides of a diamond or hexagon, so the tip rather than empty space touches the node.
    fn border(&self, place: &Placement, p: Point) -> Point {
        let (x, y) = (p.x - place.center.x, p.y - place.center.y);
        let scale = match self.shape() {
            "diamond" => {
                (2.0 * x.abs() / place.size.width + 2.0 * y.abs() / place.size.height).max(1.0)
            }
            "hexagon" => {
                (2.0 * (x.abs() + 24.0 * y.abs() / place.size.height) / place.size.width).max(1.0)
            }
            _ => return p,
        };
        Point::new(place.center.x + x / scale, place.center.y + y / scale)
    }

    fn draw_edge(
        &self,
        out: &mut String,
        points: &[Point],
        tail: Point,
        head: Point,
        directed: bool,
    ) -> Option<()> {
        if self.style("invis") {
            return Some(());
        }
        let (back, forward) = match attr(self.attrs, "dir") {
            "both" => (true, true),
            "back" => (true, false),
            "none" => (false, false),
            "forward" => (false, true),
            _ => (false, directed),
        };
        let color = self.color("color", "currentColor");
        let size = number(self.attrs, "arrowsize", 1.0, 0.25, 3.0);
        let second = points.get(1)?;
        let before_last = points[points.len() - 2];
        let start = if back {
            arrow(
                out,
                attr(self.attrs, "arrowtail"),
                tail,
                *second,
                &color,
                size,
            )
        } else {
            tail
        };
        let end = if forward {
            arrow(
                out,
                attr(self.attrs, "arrowhead"),
                head,
                before_last,
                &color,
                size,
            )
        } else {
            head
        };
        let _ = write!(
            out,
            r#"<path fill="none" d="M{:.2} {:.2}"#,
            start.x, start.y
        );
        for p in &points[1..points.len() - 1] {
            let _ = write!(out, " L{:.2} {:.2}", p.x, p.y);
        }
        let _ = write!(out, " L{:.2} {:.2}\"", end.x, end.y);
        self.stroke(out, &color);
        out.push_str("/>");
        Some(())
    }
}

/// Draw in a local frame whose origin is the tip. Return the shaft end, trimmed to keep
/// the line out of hollow arrowheads and the tips of bidirectional arrows distinct.
fn arrow(out: &mut String, kind: &str, at: Point, from: Point, color: &str, size: f64) -> Point {
    let (x, y) = (at.x - from.x, at.y - from.y);
    let len = x.hypot(y);
    if kind == "none" || len < 0.001 {
        return at;
    }
    let angle = y.atan2(x).to_degrees();
    let fill = if matches!(kind, "empty" | "onormal" | "odiamond" | "odot" | "open") {
        "var(--surface)"
    } else {
        color
    };
    let _ = write!(
        out,
        r#"<g transform="translate({:.2} {:.2}) rotate({angle:.2}) scale({size})" stroke="{color}" fill="{fill}">"#,
        at.x, at.y
    );
    let (shape, inset) = match kind {
        "dot" | "odot" => (r#"<circle cx="-4" cy="0" r="4"/>"#, 8.0),
        "diamond" | "odiamond" => (r#"<path d="M0 0 L-6 -4 L-12 0 L-6 4 Z"/>"#, 12.0),
        "vee" | "open" => (r#"<path d="M-10 -5 L0 0 L-10 5 L-7 0 Z"/>"#, 7.0),
        "tee" => (r#"<path d="M-1 -5 V5" stroke-width="2"/>"#, 1.0),
        _ => (r#"<path d="M0 0 L-9 -4 L-9 4 Z"/>"#, 9.0),
    };
    out.push_str(shape);
    out.push_str("</g>");
    let t = (inset * size / len).min(0.48);
    Point::new(at.x - x * t, at.y - y * t)
}
