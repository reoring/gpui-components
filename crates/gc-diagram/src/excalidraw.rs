//! A scene is data, not SVG. Only validated numbers, literal paint colours and
//! XML-escaped text enter this output; appState, files and links are never copied.

pub mod fonts;
mod freehand;
mod hatch;
pub mod sketch;

use super::{Colors, MAX_NATURAL, MAX_SVG_BYTES, push_css, sanitize};
use gc_diagram_model::excalidraw::{Kind, Scene, Shape};
use sketch::{Layer, Op};
use std::fmt::Write as _;

/// Notices for the bundled fonts and drawing algorithms, for display by the host.
pub const LICENSES: &str = concat!(
    include_str!("../assets/fonts/LICENSE-IBM-PLEX"),
    "\n\n",
    include_str!("../assets/fonts/LICENSE-EXCALIFONT"),
    "\n\n",
    include_str!("../assets/fonts/LICENSE-XIAOLAI"),
    "\n\n",
    include_str!("../assets/LICENSE-DRAWING")
);

pub(super) fn svg(source: &str) -> Option<String> {
    let scene = Scene::parse(source).ok()?;
    let bounds = scene.bounds()?.expand(12.);
    let mut out = header(bounds.min.x, bounds.min.y, bounds.size().x, bounds.size().y);
    if scene.background & 255 != 0 {
        let _ = write!(
            out,
            r#"<rect x="{}" y="{}" width="{}" height="{}" fill=""#,
            bounds.min.x,
            bounds.min.y,
            bounds.size().x,
            bounds.size().y
        );
        push_css(&mut out, scene.background.to_be_bytes());
        out.push_str("\"/>");
    }
    let mut budget = sketch::HATCH_BUDGET;
    for shape in scene.shapes() {
        if shape.opacity == 0. {
            continue;
        }
        let rect = shape.rect();
        let (x, y) = (rect.min.x, rect.min.y);
        let (cx, cy) = (rect.center().x, rect.center().y);
        let _ = write!(
            out,
            r#"<g transform="rotate({} {cx} {cy})" "#,
            shape.angle.to_degrees()
        );
        if shape.kind == Kind::Text {
            paint(&mut out, "fill", shape.stroke, shape.opacity);
            out.push('>');
            text(&mut out, shape, x, y)?;
        } else {
            out.push_str(r#"stroke-linejoin="round" stroke-linecap="round">"#);
            for layer in sketch::layers(shape, &mut budget) {
                path(&mut out, &layer, shape)?;
            }
        }
        out.push_str("</g>");
        if out.len() > MAX_SVG_BYTES {
            return None;
        }
    }
    out.push_str("</svg>");
    (out.len() <= MAX_SVG_BYTES).then_some(out)
}

fn path(out: &mut String, layer: &Layer, shape: &Shape) -> Option<()> {
    out.push_str("<path");
    if layer.width == 0. {
        paint(out, "fill", layer.color, shape.opacity);
    } else {
        paint(out, "stroke", layer.color, shape.opacity);
        let _ = write!(out, r#" fill="none" stroke-width="{}""#, layer.width);
        if let Some([dash, gap]) = layer.dash {
            let _ = write!(out, r#" stroke-dasharray="{dash} {gap}""#);
        }
    }
    let _ = write!(
        out,
        r#" transform="translate({} {})" d=""#,
        shape.origin.x, shape.origin.y
    );
    for &op in &layer.ops {
        match op {
            Op::Move(p) => write!(out, "M{:.2} {:.2}", p.x, p.y),
            Op::Line(p) => write!(out, "L{:.2} {:.2}", p.x, p.y),
            Op::Cubic(a, b, p) => write!(
                out,
                "C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
                a.x, a.y, b.x, b.y, p.x, p.y
            ),
            Op::Close => out.write_char('Z'),
        }
        .ok()?;
        if out.len() > MAX_SVG_BYTES {
            return None;
        }
    }
    out.push_str("\"/>");
    Some(())
}

fn header(x: f32, y: f32, w: f32, h: f32) -> String {
    let scale = (MAX_NATURAL / w.max(h)).min(1.);
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="{x} {y} {w} {h}">"#,
        w * scale,
        h * scale
    )
}

fn paint(out: &mut String, name: &str, color: u32, opacity: f32) {
    let _ = write!(out, " {name}=\"");
    let mut rgba = color.to_be_bytes();
    rgba[3] = (f32::from(rgba[3]) * opacity).round() as u8;
    if rgba[3] == 0 {
        out.push_str("none");
    } else {
        push_css(out, rgba);
    }
    out.push('"');
}

fn text(out: &mut String, shape: &Shape, x: f32, y: f32) -> Option<()> {
    for (n, line) in shape.text.split('\n').enumerate() {
        if line.is_empty() {
            continue;
        }
        let baseline = y
            + shape.font_size * n as f32 * shape.line_height
            + fonts::baseline(shape.font_family, shape.font_size, shape.line_height);
        fonts::svg_line(out, shape, line, x, baseline)?;
        if out.len() > MAX_SVG_BYTES {
            return None;
        }
    }
    Some(())
}

/// GPUI shapes ordinary labels natively but does not rotate shaped lines.
/// Return a monochrome glyph mask in local coordinates, independent of pan.
pub fn rotated_text(shape: &Shape, colors: Colors) -> Option<String> {
    let size = shape.bounds().size();
    let mut out = header(-size.x / 2., -size.y / 2., size.x, size.y);
    let _ = write!(
        out,
        r#"<g transform="rotate({})">"#,
        shape.angle.to_degrees()
    );
    let rect = shape.rect();
    text(&mut out, shape, -rect.size().x / 2., -rect.size().y / 2.)?;
    out.push_str("</g></svg>");
    sanitize(&out, colors).map(|(svg, _)| svg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_layers_and_multiline_unicode_survive_without_embedded_content() {
        let source = r##"{"type":"excalidraw","elements":[
            {"type":"arrow","x":-20,"y":35,"points":[[0,0],[-100,10]],"strokeColor":"#acf"},
            {"type":"text","x":0,"y":0,"text":"日本語 & <image/>\nLine 2","angle":0.25,"fontFamily":2},
            {"type":"image","fileId":"photo"},
            {"type":"rectangle","isDeleted":true}],
            "files":{"photo":{"dataURL":"data:image/png;base64,AAAA"}}}"##;
        let out = svg(source).unwrap();
        let doc = roxmltree::Document::parse(&out).unwrap();
        let shaft = doc.descendants().find(|n| n.has_tag_name("path")).unwrap();
        assert_eq!(shaft.attribute("transform"), Some("translate(-20 35)"));
        assert_eq!(shaft.attribute("d"), Some("M0.00 0.00L-100.00 10.00"));
        assert_eq!(shaft.attribute("fill"), Some("none"));
        assert!(out.contains("#aaccff"));
        assert!(out.contains("日本語 &amp; &lt;image/&gt;"));
        assert_eq!(
            doc.descendants().filter(|n| n.has_tag_name("text")).count(),
            2
        );
        assert!(!out.contains("data:") && !out.contains("<image"));
    }

    #[test]
    fn large_scene_metadata_does_not_count_against_the_svg_limit() {
        let metadata = "x".repeat(300 * 1024);
        let source = format!(
            r#"{{"type":"excalidraw","metadata":"{metadata}","elements":[{{"type":"ellipse","x":0,"y":0,"width":40,"height":20}}]}}"#
        );
        let output = svg(&source).unwrap();
        let doc = roxmltree::Document::parse(&output).unwrap();
        assert!(
            doc.descendants()
                .any(|n| n.has_tag_name("path")
                    && n.attribute("d").is_some_and(|d| d.ends_with('Z')))
        );
        assert!(output.len() < 2048);
    }

    #[test]
    fn a_dashed_curve_with_a_stale_background_only_emits_strokes() {
        let source = r##"{"elements":[{"type":"arrow","x":770,"y":477,"points":[[0,0],[0,104],[-306,104],[-303,-51]],"roundness":{"type":2},"backgroundColor":"#b2f2bb","strokeStyle":"dashed","roughness":1}]}"##;
        let svg = svg(source).unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let mut paths = doc.descendants().filter(|n| n.has_tag_name("path"));
        let shaft = paths.next().unwrap();
        let head = paths.next().unwrap();
        assert_eq!(shaft.attribute("fill"), Some("none"));
        assert_eq!(head.attribute("fill"), Some("none"));
        assert_eq!(shaft.attribute("d").unwrap().matches('C').count(), 3);
        assert!(shaft.has_attribute("stroke-dasharray"));
        assert!(!head.has_attribute("stroke-dasharray"));
        assert!(!svg.contains("#b2f2bb"));
    }

    #[test]
    fn rejects_active_paints_and_over_budget_output() {
        assert!(svg(r#"{"elements":[{"type":"ellipse","x":0,"y":0,"width":20,"height":30,"strokeColor":"url(https://example.org)"}]}"#).is_none());
        let many = "x\\n".repeat(15_000);
        assert!(
            svg(&format!(
                r#"{{"elements":[{{"type":"text","x":-123456.75,"y":0,"text":"{many}"}}]}}"#
            ))
            .is_none()
        );
    }
}
