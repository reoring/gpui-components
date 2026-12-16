//! Static JSON Canvas diagrams show file and link destinations without resolving them.
use std::fmt::Write as _;

use super::{MERMAID_FONTS, escape};
use gc_diagram_model::canvas::{
    Canvas, Item, Rect,
    geometry::{ARROW_LENGTH, Curve, SceneBounds},
};

fn color(item: &Item) -> &str {
    match item.text("color") {
        "1" => "var(--error)",
        "2" => "var(--warning)",
        "3" => "var(--yellow)",
        "4" => "var(--success)",
        "5" => "var(--cyan)",
        "6" => "var(--accent)",
        "" => "var(--border)",
        hex => hex, // Already restricted to CSS hex digits by the model.
    }
}

fn card(out: &mut String, item: &Item, r: Rect, i: usize) -> Option<()> {
    let Rect {
        x,
        y,
        width,
        height,
    } = r;
    let group = item.text("type") == "group";
    let paint = color(item);
    let opacity = if group { "0.12" } else { "1" };
    let fill = if group { paint } else { "var(--surface)" };
    write!(out, r#"<rect x="{x}" y="{y}" width="{width}" height="{height}" rx="8" fill="{fill}" fill-opacity="{opacity}" stroke="{paint}" stroke-width="2"/>"#).ok()?;
    let label = match item.text("type") {
        "file" if !item.text("subpath").is_empty() => {
            std::borrow::Cow::Owned(format!("{}{}", item.caption(), item.text("subpath")))
        }
        "group" if item.caption().is_empty() => std::borrow::Cow::Borrowed(item.text("background")),
        _ => std::borrow::Cow::Borrowed(item.caption()),
    };
    if label.is_empty() {
        return Some(());
    }
    let text = if item.text("type") == "link" {
        "var(--accent)"
    } else {
        "currentColor"
    };
    let weight = if group { 600 } else { 400 };
    write!(out, r#"<clipPath id="card{i}"><rect x="{x}" y="{y}" width="{width}" height="{height}"/></clipPath><g clip-path="url(#card{i})" fill="{text}" font-weight="{weight}">"#).ok()?;
    let mut row = 0;
    let mut line = String::new();
    let mut used = 0;
    for c in label.chars().chain(['\n']) {
        let advance = if c.is_ascii() { 8 } else { 14 };
        if c == '\n' || (!line.is_empty() && used + advance > width - 20) {
            let baseline = y + 22 + row * 19;
            write!(
                out,
                r#"<text x="{}" y="{baseline}">{}</text>"#,
                x + 10,
                escape(&line)
            )
            .ok()?;
            row += 1;
            if row >= 96 || row * 19 + 8 >= height || out.len() > super::MAX_SVG_BYTES {
                break;
            }
            line.clear();
            used = 0;
        }
        if c != '\n' && !c.is_control() {
            line.push(c);
            used += advance;
        }
    }
    out.push_str("</g>");
    Some(())
}

pub(super) fn svg(source: &str) -> Option<String> {
    let canvas = Canvas::parse(source).ok()?;
    let mut bounds = SceneBounds::for_cards(canvas.rects())?;
    let curves = canvas
        .edges()
        .iter()
        .zip(canvas.endpoints())
        .map(|(edge, &(a, b))| {
            let curve = Curve::new(canvas.rects()[a], canvas.rects()[b], edge);
            for p in curve.points {
                bounds.include(p);
            }
            curve
        })
        .collect::<Vec<_>>();
    let span = bounds.max - bounds.min;
    let (w, h) = (span.x + 48., span.y + 48.);
    let scale = (1600. / w.max(h)).min(1.);
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="{} {} {w} {h}" font-family="{MERMAID_FONTS}" font-size="14">"#,
        (w * scale).ceil(),
        (h * scale).ceil(),
        bounds.min.x - 24.,
        bounds.min.y - 24.
    );
    for (i, (node, &rect)) in canvas.nodes().iter().zip(canvas.rects()).enumerate() {
        card(&mut out, node, rect, i)?;
        if out.len() > super::MAX_SVG_BYTES {
            return None;
        }
    }
    for (edge, curve) in canvas.edges().iter().zip(curves) {
        let paint = if edge.text("color").is_empty() {
            "var(--muted)"
        } else {
            color(edge)
        };
        let [a, b, c, d] = curve.points;
        write!(out, r#"<path fill="none" stroke="{paint}" stroke-width="2" d="M {} {} C {} {},{} {},{} {}"/>"#, a.x,a.y,b.x,b.y,c.x,c.y,d.x,d.y).ok()?;
        for [l, tip, r] in curve.arrowheads(ARROW_LENGTH) {
            write!(
                out,
                r#"<path fill="{paint}" d="M {} {} L {} {} L {} {} Z"/>"#,
                l.x, l.y, tip.x, tip.y, r.x, r.y
            )
            .ok()?;
        }
        if !edge.caption().is_empty() {
            let mid = curve.at(0.5);
            let text: String = edge
                .caption()
                .chars()
                .filter(|c| !c.is_control())
                .take(96)
                .collect();
            let width = text
                .chars()
                .map(|c| if c.is_ascii() { 10 } else { 18 })
                .sum::<u32>() as f32
                + 12.;
            write!(out, r#"<rect x="{}" y="{}" width="{width}" height="26" rx="5" fill="var(--paper)"/><text x="{}" y="{}" text-anchor="middle" font-size="18" fill="currentColor">{}</text>"#, mid.x-width*0.5, mid.y-13., mid.x, mid.y+6., escape(&text)).ok()?;
        }
        if out.len() > super::MAX_SVG_BYTES {
            return None;
        }
    }
    out.push_str("</svg>");
    (out.len() <= super::MAX_SVG_BYTES).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_positions_unicode_destinations_and_direction() {
        let s = svg(r##"{"nodes":[{"type":"text","id":"a","x":-300,"y":-10,"width":240,"height":70,"text":"<script>日本語 &"},{"type":"file","id":"b","x":100,"y":-10,"width":200,"height":90,"file":"hello.md","subpath":"#a"}],"edges":[{"id":"x","fromNode":"a","toNode":"b","fromEnd":"arrow","toEnd":"arrow","label":"A&B"}]}"##).unwrap();
        let doc = roxmltree::Document::parse(&s).unwrap();
        assert!(
            doc.root_element()
                .attribute("viewBox")
                .unwrap()
                .starts_with("-324 ")
        );
        assert!(s.contains("hello.md#a"));
        assert!(s.contains("&lt;script&gt;日本語 &amp;"));
        assert!(s.contains("A&amp;B"));
        assert_eq!(s.matches(" L ").count(), 4);
        assert!(!s.contains("href="));
    }

    #[test]
    fn invalid_and_oversized_diagrams_do_not_rasterize() {
        assert!(svg(r#"{"nodes":[{"type":"unknown"}]}"#).is_none());
        let card =
            r#"{"nodes":[{"type":"text","id":"a","text":"A","x":0,"y":0,"width":80,"height":60}]}"#;
        assert!(svg(&format!("{}{card}", " ".repeat(256 * 1024))).is_some());
        assert!(svg(&format!("{}{card}", " ".repeat(2 * 1024 * 1024))).is_none());
    }
}
