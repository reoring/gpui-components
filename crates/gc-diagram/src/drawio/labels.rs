//! HTML labels are text, not SVG markup. Preserve line breaks, common entities
//! and Unicode, but never transfer an HTML element, attribute or URL into SVG.

use std::borrow::Cow;
use std::fmt::Write;

use super::{Cell, MAX_SVG_BYTES, Page, Point, Rect, escape};

fn entity(name: &str) -> Option<char> {
    match name {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "apos" => Some('\''),
        "quot" => Some('"'),
        "nbsp" => Some('\u{a0}'),
        "ndash" => Some('–'),
        "mdash" => Some('—'),
        "bull" => Some('•'),
        "rarr" => Some('→'),
        _ => {
            let number = name.strip_prefix('#')?;
            let code = if let Some(hex) = number.strip_prefix(['x', 'X']) {
                u32::from_str_radix(hex, 16).ok()?
            } else {
                number.parse().ok()?
            };
            char::from_u32(code).filter(|c| !c.is_control() || matches!(*c, '\n' | '\t'))
        }
    }
}

fn text<'a>(cell: &Cell<'a>) -> Option<Cow<'a, str>> {
    let mut rest = cell.value;
    if cell.style.get("html") == "0"
        || !(rest.contains('<') || (cell.style.on("html") && rest.contains('&')))
    {
        return Some(Cow::Borrowed(rest));
    }
    let mut plain = String::with_capacity(rest.len());
    while !rest.is_empty() {
        let i = rest.find(['<', '&']).unwrap_or(rest.len());
        plain.push_str(&rest[..i]);
        rest = &rest[i..];
        if let Some(tail) = rest.strip_prefix('<') {
            if tail.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/')
                && let Some((tag, after)) = tail.split_once('>')
            {
                let name = tag
                    .trim_start_matches('/')
                    .split([' ', '/', '\t', '\r', '\n'])
                    .next()?
                    .to_ascii_lowercase();
                match name.as_str() {
                    "img" | "image" | "script" | "style" | "iframe" | "object" | "embed"
                    | "video" | "audio" | "svg" | "link" => return None,
                    "br" => plain.push('\n'),
                    "div" | "p" | "li" | "tr" | "h1" | "h2" | "h3"
                        if !plain.is_empty() && !plain.ends_with('\n') =>
                    {
                        plain.push('\n')
                    }
                    _ => {}
                }
                rest = after;
            } else {
                plain.push('<');
                rest = tail;
            }
        } else if let Some(tail) = rest.strip_prefix('&') {
            if let Some(end) = tail.bytes().take(12).position(|b| b == b';')
                && let Some(c) = entity(&tail[..end])
            {
                plain.push(c);
                rest = &tail[end + 1..];
            } else {
                plain.push('&');
                rest = tail;
            }
        }
    }
    Some(Cow::Owned(plain))
}

// Estimate advances for layout, never truncate by byte count. Break at word
// boundaries when possible; Japanese text can wrap between characters.
fn lines(text: &str, size: f64, limit: f64) -> Vec<(&str, f64)> {
    let mut result = Vec::new();
    for line in text.lines() {
        let mut start = 0;
        let mut space = None;
        let mut width = 0.;
        for (i, c) in line.char_indices() {
            let advance = size
                * if c.is_ascii_whitespace() {
                    0.35
                } else if c.is_ascii() {
                    0.6
                } else {
                    1.
                };
            if c.is_ascii_whitespace() && i > start {
                space = Some((i, width));
            }
            if width + advance > limit && i > start {
                if let Some((end, before)) = space.take() {
                    result.push((&line[start..end], before));
                    start = end + 1;
                    width -= before + size * 0.35;
                } else {
                    result.push((&line[start..i], width));
                    start = i;
                    width = 0.;
                }
            }
            width += advance;
        }
        result.push((&line[start..], width));
    }
    result
}

// labelPadding follows CSS shorthand: all, vertical/horizontal, or individual sides.
fn padding(value: &str) -> Option<[f64; 4]> {
    let mut parts = value.split_whitespace();
    let Some(top) = parts.next() else {
        return Some([0., 2., 0., 2.]);
    };
    let amount = |part: &str| {
        super::number(Some(part.trim_end_matches("px")), 0.).map(|n| n.clamp(0., 256.))
    };
    let top = amount(top)?;
    let right = parts.next().map_or(Some(top), amount)?;
    let bottom = parts.next().map_or(Some(top), amount)?;
    let left = parts.next().map_or(Some(right), amount)?;
    Some([top, right, bottom, left])
}

impl Page {
    pub(super) fn label(
        &mut self,
        cell: &Cell,
        mut rect: Rect,
        center: Point,
        edge: bool,
    ) -> Option<()> {
        let s = &cell.style;
        if cell.value.is_empty() || s.on("noLabel") {
            return Some(());
        }
        let plain = text(cell)?;
        let plain = plain.trim();
        if plain.is_empty() {
            return Some(());
        }
        let size = s.num("fontSize", 12.)?.clamp(1., 256.);
        let line_height = size * 1.2;
        let pad = s.num("spacing", 2.)?;
        let color = s.paint("fontColor", "currentColor")?;
        let alpha = s.num("textOpacity", 100.)?.clamp(0., 100.) / 100.;
        let flags = s.num("fontStyle", 0.)? as u8;
        let vertical = s.get("horizontal") == "0";
        rect.pos = rect.pos.translated(cell.offset);
        match s.get("labelPosition") {
            "left" => rect.pos.x -= rect.w,
            "right" => rect.pos.x += rect.w,
            _ => {}
        }
        match s.get("verticalLabelPosition") {
            "top" => rect.pos.y -= rect.h,
            "bottom" => rect.pos.y += rect.h,
            _ => {}
        }
        let pivot = rect.center();
        if vertical {
            std::mem::swap(&mut rect.w, &mut rect.h);
            rect.pos = Point {
                x: pivot.x - rect.w / 2.,
                y: pivot.y - rect.h / 2.,
            };
        }
        let limit = if s.get("whiteSpace") == "wrap" && rect.w > 0. {
            (rect.w - 2. * pad).max(size)
        } else {
            f64::INFINITY
        };
        let lines = lines(plain, size, limit);
        let w = lines.iter().map(|line| line.1).fold(0., f64::max);
        let h = lines.len() as f64 * line_height;
        let (x, left, anchor) = match s.get("align") {
            "left" => {
                let x = rect.pos.x + pad + s.num("spacingLeft", 0.)?;
                (x, x, "start")
            }
            "right" => {
                let x = rect.pos.x + rect.w - pad - s.num("spacingRight", 0.)?;
                (x, x - w, "end")
            }
            _ => (pivot.x, pivot.x - w / 2., "middle"),
        };
        let top = match s.get("verticalAlign") {
            "top" => rect.pos.y + pad + s.num("spacingTop", 0.)?,
            "bottom" => rect.pos.y + rect.h - h - pad - s.num("spacingBottom", 0.)?,
            _ => pivot.y - h / 2.,
        };
        let bg = match s.get("labelBackgroundColor") {
            "" | "default" => match s.get("defaultLabelBackgroundColor") {
                "" if !edge => Some("none"),
                "" | "page" => None,
                _ => Some(s.paint("defaultLabelBackgroundColor", "none")?),
            },
            "page" => None,
            _ => Some(s.paint("labelBackgroundColor", "none")?),
        };
        let [t, r, b, l] = if bg == Some("none") {
            [0.; 4]
        } else {
            padding(s.get("labelPadding"))?
        };
        let bounds = Rect {
            pos: Point {
                x: left - l,
                y: top - t,
            },
            w: w + l + r,
            h: h + t + b,
        };
        for (u, v) in [(0., 0.), (1., 0.), (1., 1.), (0., 1.)] {
            let mut p = bounds.at(u, v);
            if vertical {
                p = p.rotate(pivot, -90.);
            }
            self.include(p.rotate(center, cell.angle))?;
        }
        let out = &mut self.body;
        if vertical {
            write!(
                out,
                r#"<g transform="rotate(-90 {} {})">"#,
                pivot.x, pivot.y
            )
            .ok()?;
        }
        let bg = bg.unwrap_or(&self.background);
        if bg != "none" {
            write!(
                out,
                r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{bg}"/>"#,
                bounds.pos.x, bounds.pos.y, bounds.w, bounds.h
            )
            .ok()?;
        }
        write!(out, r#"<text text-anchor="{anchor}" fill="{color}" fill-opacity="{alpha}" font-size="{size}""#).ok()?;
        if flags & 1 != 0 {
            out.push_str(" font-weight=\"bold\"");
        }
        if flags & 2 != 0 {
            out.push_str(" font-style=\"italic\"");
        }
        if flags & 4 != 0 {
            out.push_str(" text-decoration=\"underline\"");
        }
        out.push('>');
        for (i, (line, _)) in lines.iter().enumerate() {
            let y = top + size + line_height * i as f64;
            write!(out, r#"<tspan x="{x}" y="{y}">{}</tspan>"#, escape(line)).ok()?;
            if out.len() > MAX_SVG_BYTES {
                return None;
            }
        }
        out.push_str("</text>");
        if vertical {
            out.push_str("</g>");
        }
        Some(())
    }
}
