//! Draw shapes in their local frame; only rotation (not flips) applies to text.

use std::fmt::Write;

use super::{Cell, Page, Point, Rect};

/// Shape-specific label bounds are local to the unflipped shape. Inset the
/// corresponding physical side when direction or a flip moves the lid/wave.
fn label_band(
    frame: &mut Rect,
    mut top: f64,
    mut bottom: f64,
    direction: i32,
    flip_x: bool,
    flip_y: bool,
) {
    let horizontal = matches!(direction, -90 | 90);
    if (direction == 90 || direction == 180) ^ (if horizontal { flip_x } else { flip_y }) {
        std::mem::swap(&mut top, &mut bottom);
    }
    if horizontal {
        frame.pos.x += top;
        frame.w = (frame.w - top - bottom).max(0.);
    } else {
        frame.pos.y += top;
        frame.h = (frame.h - top - bottom).max(0.);
    }
}

impl Page {
    pub(super) fn vertex(&mut self, cell: &Cell) -> Option<()> {
        let s = &cell.style;
        let shape = s.get("shape");
        let mut frame = cell.frame;
        let center = frame.center();
        let Point { x, y } = center;
        if shape == "group" && cell.value.is_empty() {
            return Some(());
        }
        if cell.angle != 0. {
            write!(
                self.body,
                r#"<g transform="rotate({} {x} {y})">"#,
                cell.angle
            )
            .ok()?;
        }
        let text_only = matches!(shape, "text" | "label" | "group" | "edgeLabel");
        if !text_only || s.0.contains_key("fillColor") || s.0.contains_key("strokeColor") {
            self.bounds(frame, center, cell.angle)?;
            let (w, h, direction) = match s.get("direction") {
                "north" => (frame.h, frame.w, -90),
                "south" => (frame.h, frame.w, 90),
                "west" => (frame.w, frame.h, 180),
                _ => (frame.w, frame.h, 0),
            };
            let sx = if s.on("flipH") { -1 } else { 1 };
            let sy = if s.on("flipV") { -1 } else { 1 };
            let fill = s.paint("fillColor", if text_only { "none" } else { "white" })?;
            let alpha = s.num("opacity", 100.)?.clamp(0., 100.)
                * s.num("fillOpacity", 100.)?.clamp(0., 100.)
                / 10000.;
            let (a, b) = (w / 2., h / 2.);
            let out = &mut self.body;
            write!(out, r#"<g transform="translate({x} {y}) scale({sx} {sy}) rotate({direction}) translate({} {})" fill="{fill}" fill-opacity="{alpha}""#, -a, -b).ok()?;
            if !text_only || s.0.contains_key("strokeColor") {
                s.stroke(out)?;
            }
            out.push('>');
            match shape {
                "ellipse" | "doubleEllipse" => {
                    write!(out, r#"<ellipse cx="{a}" cy="{b}" rx="{a}" ry="{b}"/>"#).ok()?;
                    if (shape == "doubleEllipse" || s.on("double")) && a.min(b) > 3. {
                        write!(
                            out,
                            r#"<ellipse cx="{a}" cy="{b}" rx="{}" ry="{}" fill="none"/>"#,
                            a - 3.,
                            b - 3.
                        )
                        .ok()?;
                    }
                }
                "rhombus" | "diamond" | "mxgraph.flowchart.decision" => {
                    write!(out, r#"<polygon points="{a},0 {w},{b} {a},{h} 0,{b}"/>"#).ok()?;
                }
                "triangle" => write!(out, r#"<polygon points="0,0 {w},{b} 0,{h}"/>"#).ok()?,
                "hexagon" | "parallelogram" | "trapezoid" | "step" | "mxgraph.flowchart.data" => {
                    let d = (w * s.num("size", 0.2)?).clamp(0., a);
                    let e = w - d;
                    match shape {
                        "hexagon" => write!(
                            out,
                            r#"<polygon points="{d},0 {e},0 {w},{b} {e},{h} {d},{h} 0,{b}"/>"#
                        ),
                        "trapezoid" => {
                            write!(out, r#"<polygon points="{d},0 {e},0 {w},{h} 0,{h}"/>"#)
                        }
                        "step" => write!(
                            out,
                            r#"<polygon points="0,0 {e},0 {w},{b} {e},{h} 0,{h} {d},{b}"/>"#
                        ),
                        _ => write!(out, r#"<polygon points="{d},0 {w},0 {e},{h} 0,{h}"/>"#),
                    }
                    .ok()?;
                }
                "cylinder" | "cylinder3" | "mxgraph.flowchart.database" => {
                    let d = match shape {
                        "cylinder3" => s.num("size", 15.)?,
                        "cylinder" if s.0.contains_key("size") => s.num("size", 0.15)? * h,
                        _ => (h * 0.2).min(40.),
                    }
                    .clamp(0., b);
                    let lid = s.get("lid") != "0";
                    if d == 0. {
                        write!(out, r#"<rect width="{w}" height="{h}"/>"#).ok()?;
                    } else {
                        // The lower arc of the lid is a stroke, never a second
                        // filled subpath: winding it backwards cuts a hole.
                        let top = if lid { d } else { 0. };
                        let sweep = u8::from(lid);
                        write!(out, r#"<path d="M0 {top} A{a} {d} 0 0 {sweep} {w} {top} V{} A{a} {d} 0 0 1 0 {} Z"/>"#, h - d, h - d).ok()?;
                        if lid {
                            write!(
                                out,
                                r#"<path fill="none" d="M0 {d} A{a} {d} 0 0 0 {w} {d}"/>"#
                            )
                            .ok()?;
                        }
                    }
                    if s.on("boundedLbl") {
                        let r = if lid { d } else { d / 2. };
                        let bottom = if shape == "cylinder3" { r * 0.3 } else { 0. };
                        label_band(&mut frame, 2. * r, bottom, direction, sx < 0, sy < 0);
                    }
                }
                "cloud" => {
                    write!(out, r#"<path transform="scale({} {})" d="M20 80 C-5 80 -5 40 14 40 C8 16 30 4 40 20 C47 -9 80 0 80 25 C101 20 106 62 90 67 C95 90 72 100 57 88 C45 105 22 100 20 80Z"/>"#, w / 100., h / 100.).ok()?;
                }
                "document" | "mxgraph.flowchart.document" => {
                    let wave = h * s.num("size", 0.3)?.clamp(0., 1.);
                    let mid = h - wave / 2.;
                    write!(
                        out,
                        r#"<path d="M0 0 H{w} V{mid} Q{} {} {a} {mid} Q{} {} 0 {mid} Z"/>"#,
                        w * 0.75,
                        h - 1.4 * wave,
                        w * 0.25,
                        h + 0.4 * wave
                    )
                    .ok()?;
                    if s.on("boundedLbl") {
                        label_band(&mut frame, 0., wave, direction, sx < 0, sy < 0);
                    }
                }
                "note" => {
                    let d = s.num("size", 16.)?.clamp(0., a.min(b));
                    let e = w - d;
                    write!(
                        out,
                        r#"<path d="M0 0 H{e} L{w} {d} V{h} H0 Z M{e} 0 V{d} H{w}"/>"#
                    )
                    .ok()?;
                }
                "line" => write!(out, r#"<path d="M0 {b} H{w}"/>"#).ok()?,
                "umlActor" => {
                    let r = a.min(h / 8.);
                    write!(out, r#"<circle cx="{a}" cy="{r}" r="{r}"/><path fill="none" d="M{a} {} V{} L0 {h} M{a} {} L{w} {h} M0 {} H{w}"/>"#, 2. * r, h * 0.62, h * 0.62, h * 0.36).ok()?;
                }
                ""
                | "rectangle"
                | "rounded"
                | "group"
                | "label"
                | "edgeLabel"
                | "text"
                | "swimlane"
                | "table"
                | "tableRow"
                | "process"
                | "mxgraph.flowchart.process"
                | "mxgraph.flowchart.terminator" => {
                    let rx = if shape == "mxgraph.flowchart.terminator" {
                        a.min(b)
                    } else if s.on("rounded") || shape == "rounded" {
                        let arc = s.num("arcSize", 15.)?;
                        let radius = if s.on("absoluteArcSize") {
                            arc / 2.
                        } else {
                            w.min(h) * arc / 100.
                        };
                        radius.clamp(0., a.min(b))
                    } else {
                        0.
                    };
                    write!(out, r#"<rect width="{w}" height="{h}" rx="{rx}"/>"#).ok()?;
                    if shape == "process" {
                        let d = (w * s.num("size", 0.1)?).clamp(0., a);
                        write!(out, r#"<path d="M{d} 0 V{h} M{} 0 V{h}"/>"#, w - d).ok()?;
                    }
                    if matches!(shape, "swimlane" | "table") {
                        let start = s.num("startSize", 23.)?;
                        if s.get("horizontal") == "0" {
                            frame.w = start.clamp(0., w);
                            write!(out, r#"<path d="M{} 0 V{h}"/>"#, frame.w).ok()?;
                        } else {
                            frame.h = start.clamp(0., h);
                            write!(out, r#"<path d="M0 {} H{w}"/>"#, frame.h).ok()?;
                        }
                    }
                }
                _ => return None,
            }
            out.push_str("</g>");
        }
        self.label(cell, frame, center, false)?;
        if cell.angle != 0. {
            self.body.push_str("</g>");
        }
        Some(())
    }
}
