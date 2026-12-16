//! Emit boxes directly rather than adapting latex-rust's point-sized SVG after the fact:
//! this lets us bound the output as it grows, include actual ink (e.g. italic overhang),
//! and position the page's fallback glyphs in the same coordinate system as STIX.

use std::collections::HashMap;
use std::fmt::Write;
use std::ops::Range;

use latex_rust::ttf_parser::{GlyphId, OutlineBuilder, Rect};
use latex_rust::{BoxContent, Dim, MathBox, MathFont};

use super::super::{MAX_NATURAL, MAX_SVG_BYTES, MERMAID_FONTS};

const EM: f64 = 22.0;
const PADDING: f64 = 5.0;

fn px(dim: &Dim) -> Option<f64> {
    let (num, den) = dim.as_ratio()?;
    let value = EM * num as f64 / den as f64;
    (value.abs() <= f64::from(MAX_NATURAL)).then_some(value)
}

pub(super) fn svg(layout: &MathBox, font: &MathFont) -> Option<String> {
    let mut painter = Painter {
        font,
        body: String::new(),
        paths: HashMap::new(),
        left: 0.0,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
    };
    painter.paint(layout, 0.0, 0.0)?;
    let x = painter.left - PADDING;
    let y = painter.top - PADDING;
    let width = (painter.right + PADDING - x).ceil();
    let height = (painter.bottom + PADDING - y).ceil();
    if painter.body.is_empty() || width.max(height) > f64::from(MAX_NATURAL) {
        return None;
    }
    let header = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="{x} {y} {width} {height}" fill="currentColor" font-family="{MERMAID_FONTS}">"#
    );
    painter.body.push_str("</svg>");
    if header.len() + painter.body.len() > MAX_SVG_BYTES {
        return None;
    }
    painter.body.insert_str(0, &header);
    Some(painter.body)
}

struct Painter<'a> {
    font: &'a MathFont,
    body: String,
    // Byte ranges into body; a repeated glyph needn't be outlined or formatted again.
    paths: HashMap<u16, (Range<usize>, Rect)>,
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Painter<'_> {
    fn include(&mut self, x: f64, y: f64) {
        self.left = self.left.min(x);
        self.top = self.top.min(y);
        self.right = self.right.max(x);
        self.bottom = self.bottom.max(y);
    }

    fn paint(&mut self, bx: &MathBox, x: f64, baseline: f64) -> Option<()> {
        use BoxContent::*;
        let y = baseline - px(&bx.shift)?;
        match &bx.content {
            Empty | Kern(_) => {}
            Glyph {
                glyph_id, scale, ..
            } => {
                let scale = px(scale)? / f64::from(self.font.units_per_em());
                self.glyph(*glyph_id, x, y, scale)?;
            }
            HList(children) => {
                let mut cursor = x;
                for child in children {
                    self.paint(child, cursor, y)?;
                    cursor += px(&child.width)?;
                }
            }
            VList(children) => {
                // First child sits on this baseline. Following boxes stack below it,
                // with their height measured up from their own baseline.
                let mut bottom = y;
                for (i, child) in children.iter().enumerate() {
                    let baseline = if i == 0 {
                        y
                    } else {
                        bottom + px(&child.height)?
                    };
                    self.paint(child, x, baseline)?;
                    bottom = baseline + px(&child.depth)?;
                }
            }
            Overlap(children) => {
                for child in children {
                    self.paint(child, x, y)?;
                }
            }
            Rule | Frame { .. } => {
                let w = px(&bx.width)?;
                let top = y - px(&bx.height)?;
                let h = y + px(&bx.depth)? - top;
                if w > 0.0 && h > 0.0 {
                    self.include(x, top);
                    self.include(x + w, top + h);
                    write!(
                        self.body,
                        r#"<rect x="{x}" y="{top}" width="{w}" height="{h}""#
                    )
                    .ok()?;
                    if let Frame {
                        thickness, inner, ..
                    } = &bx.content
                    {
                        write!(
                            self.body,
                            r#" fill="none" stroke="currentColor" stroke-width="{}"/>"#,
                            px(thickness)?
                        )
                        .ok()?;
                        self.paint(inner, x, y)?;
                    } else {
                        self.body.push_str("/>");
                    }
                }
            }
            Line {
                x1,
                y1,
                x2,
                y2,
                thickness,
            } => {
                let (x1, y1) = (x + px(x1)?, y - px(y1)?);
                let (x2, y2) = (x + px(x2)?, y - px(y2)?);
                self.include(x1, y1);
                self.include(x2, y2);
                write!(self.body, r#"<line x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}" stroke="currentColor" stroke-width="{}"/>"#, px(thickness)?).ok()?;
            }
            Color(tag, _) => {
                let ch = char::from_u32(u32::from_be_bytes([0, tag.r, tag.g, tag.b]))?;
                let size = px(&bx.width)?;
                self.include(x, y - px(&bx.height)?);
                self.include(x + size, y + px(&bx.depth)?);
                write!(
                    self.body,
                    r#"<text x="{x}" y="{y}" font-size="{size}">{ch}</text>"#
                )
                .ok()?;
            }
            BackColor(..) => return None,
        }
        (self.body.len() <= MAX_SVG_BYTES).then_some(())
    }

    fn glyph(&mut self, id: u16, x: f64, y: f64, scale: f64) -> Option<()> {
        self.body.push_str(r#"<path d=""#);
        let bounds = if let Some((range, bounds)) = self.paths.get(&id) {
            self.body.extend_from_within(range.clone());
            *bounds
        } else {
            let start = self.body.len();
            let bounds = self
                .font
                .face()
                .outline_glyph(GlyphId(id), &mut Path(&mut self.body))?;
            self.paths.insert(id, (start..self.body.len(), bounds));
            bounds
        };
        // Font outlines are y-up, unlike SVG and the page.
        self.include(
            x + scale * f64::from(bounds.x_min),
            y - scale * f64::from(bounds.y_max),
        );
        self.include(
            x + scale * f64::from(bounds.x_max),
            y - scale * f64::from(bounds.y_min),
        );
        write!(
            self.body,
            r#"" transform="translate({x} {y}) scale({scale} -{scale})"/>"#
        )
        .ok()
    }
}

struct Path<'a>(&'a mut String);

impl OutlineBuilder for Path<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let _ = write!(self.0, "M{x} {y}");
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let _ = write!(self.0, "L{x} {y}");
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let _ = write!(self.0, "Q{x1} {y1} {x} {y}");
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let _ = write!(self.0, "C{x1} {y1} {x2} {y2} {x} {y}");
    }
    fn close(&mut self) {
        self.0.push('Z');
    }
}
