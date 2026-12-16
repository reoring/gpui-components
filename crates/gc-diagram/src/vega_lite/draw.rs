use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};
use std::fmt::Write;

use super::super::{MAX_SVG_BYTES, MERMAID_FONTS, escape};
use super::{COLOR, Cell, Layer, Mark, ORDER, Row, Scale, TEXT, THETA, Value, X, Y, flag, number};

fn text_width(s: &str) -> f64 {
    s.chars().map(|c| if c.is_ascii() { 7. } else { 13. }).sum()
}

fn label(out: &mut String, x: f64, y: f64, s: &str, anchor: &str, angle: f64) {
    if s.is_empty() {
        return;
    }
    let _ = write!(
        out,
        r#"<text transform="translate({x:.2} {y:.2}) rotate({angle:.2})" text-anchor="{anchor}">{}</text>"#,
        escape(s)
    );
}

fn longest(scale: &Scale<'_>) -> f64 {
    scale
        .ticks
        .iter()
        .map(|(_, s)| text_width(s))
        .fold(0., f64::max)
}

struct Plot<'a> {
    size: [f64; 2],
    axes: Option<[Scale<'a>; 2]>,
    color: Option<Scale<'a>>,
}

pub(super) fn chart(
    layers: &[Layer<'_>],
    width: f64,
    height: f64,
    title: &str,
    radial: bool,
) -> Option<String> {
    let axes = if radial {
        None
    } else {
        Some([Scale::build(layers, X)?, Scale::build(layers, Y)?])
    };
    let color = if layers.iter().any(|l| l.channels[COLOR].is_some()) {
        Some(Scale::build(layers, COLOR)?)
    } else {
        None
    };
    let plot = Plot {
        size: [width, height],
        axes,
        color,
    };
    let (mut left, mut right, mut bottom, mut angle) = (16_f64, 16_f64, 16_f64, 0_f64);
    let top = if title.is_empty() { 18. } else { 44. };
    if let Some([x, y]) = &plot.axes {
        let length = longest(x);
        let x_step = width / x.ticks.len().max(1) as f64;
        angle = x
            .angle
            .unwrap_or(if length + 6. > x_step { -50. } else { 0. });
        let (sin, cos) = angle.to_radians().sin_cos();
        if !x.hidden {
            bottom += 18. - length * sin + if x.title.is_empty() { 0. } else { 20. };
            left = left.max(12. + length * cos * if angle == 0. { 0.5 } else { 1. });
            if angle == 0. {
                right += length * 0.5;
            }
        }
        if !y.hidden {
            left = left.max(24. + longest(y) + if y.title.is_empty() { 0. } else { 20. });
        }
    }
    let mut full_height = top + height + bottom;
    let legend_x = width + right + 10.;
    if let Some(legend) = plot.color.as_ref().filter(|s| !s.hidden) {
        right += 42. + longest(legend).max(text_width(&legend.title));
        full_height = full_height.max(top + 40. + legend.ticks.len() as f64 * 21.);
    }
    let full_width = (left + width + right).max(32. + text_width(title) * 1.3);
    if full_width > 8192. || full_height > 8192. {
        return None;
    }
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{full_width:.2}" height="{full_height:.2}" viewBox="0 0 {full_width:.2} {full_height:.2}" font-family="{MERMAID_FONTS}" font-size="12" fill="currentColor">"#
    );
    if !title.is_empty() {
        out.push_str(r#"<g font-size="16" font-weight="bold">"#);
        label(&mut out, full_width / 2., 22., title, "middle", 0.);
        out.push_str("</g>");
    }
    let _ = write!(out, r#"<g transform="translate({left:.2} {top:.2})">"#);
    if let Some([x, y]) = &plot.axes {
        if !x.hidden {
            for (t, s) in &x.ticks {
                let px = t * width;
                let y0 = if x.grid { 0. } else { height };
                let _ = write!(
                    out,
                    r#"<path d="M{px:.2} {y0:.2}V{:.2}" stroke="var(--border)"/>"#,
                    height + 5.
                );
                label(
                    &mut out,
                    px,
                    height + 19.,
                    s,
                    if angle == 0. { "middle" } else { "end" },
                    angle,
                );
            }
            let _ = write!(
                out,
                r#"<path d="M0 {height:.2}H{width:.2}" stroke="var(--muted)"/>"#
            );
            label(
                &mut out,
                width / 2.,
                height + bottom - 9.,
                &x.title,
                "middle",
                0.,
            );
        }
        if !y.hidden {
            for (t, s) in &y.ticks {
                let py = t * height;
                let x1 = if y.grid { width } else { 0. };
                let _ = write!(
                    out,
                    r#"<path d="M-5 {py:.2}H{x1:.2}" stroke="var(--border)"/>"#
                );
                label(&mut out, -9., py + 4., s, "end", 0.);
            }
            let _ = write!(out, r#"<path d="M0 0V{height:.2}" stroke="var(--muted)"/>"#);
            label(&mut out, 14. - left, height / 2., &y.title, "middle", -90.);
        }
    }
    if let Some(legend) = plot.color.as_ref().filter(|s| !s.hidden) {
        label(&mut out, legend_x, 10., &legend.title, "start", 0.);
        for (i, (_, name)) in legend.ticks.iter().enumerate() {
            let y = 22. + i as f64 * 21.;
            let (paint, opacity) = legend.swatch(i);
            let _ = write!(
                out,
                r#"<rect x="{legend_x:.2}" y="{y}" width="12" height="12" rx="2" fill="{paint}" fill-opacity="{opacity:.3}"/>"#
            );
            label(&mut out, legend_x + 18., y + 11., name, "start", 0.);
        }
    }
    for layer in layers {
        match layer.mark {
            Mark::Line | Mark::Area => plot.paths(layer, &mut out)?,
            Mark::Arc => plot.arcs(layer, &mut out)?,
            _ => plot.marks(layer, &mut out)?,
        }
        if out.len() > MAX_SVG_BYTES {
            return None;
        }
    }
    out.push_str("</g></svg>");
    (out.len() <= MAX_SVG_BYTES).then_some(out)
}

impl Plot<'_> {
    fn paint<'a>(&'a self, layer: &'a Layer<'_>, row: &Row<'_>) -> Option<(&'a str, f64)> {
        let (paint, alpha) = if layer.channels[COLOR].is_some() {
            self.color.as_ref()?.paint(row.cells[COLOR])?
        } else {
            (layer.paint, 1.)
        };
        Some((paint, alpha * number(layer.style, "opacity", 1., 0., 1.)?))
    }

    fn position(&self, row: &Row<'_>) -> Option<[f64; 2]> {
        let [x, y] = self.axes.as_ref()?;
        Some([
            x.pos(row.cells[X])? * self.size[X],
            y.pos(row.cells[Y])? * self.size[Y],
        ])
    }

    fn base(&self, row: &Row<'_>, m: usize) -> Option<f64> {
        let scale = &self.axes.as_ref()?[m];
        let t = match row.base {
            Some(n) => scale.pos(Cell::Number(n))?,
            None => scale.baseline()?,
        };
        Some(t * self.size[m])
    }

    fn marks(&self, layer: &Layer<'_>, out: &mut String) -> Option<()> {
        let style = layer.style;
        for row in &layer.rows {
            let (paint, alpha) = self.paint(layer, row)?;
            let [x, y] = self.position(row)?;
            match layer.mark {
                Mark::Bar => {
                    let m = layer.measure;
                    let d = 1 - m;
                    let base = self.base(row, m)?;
                    let band = self.axes.as_ref()?[d].bandwidth(self.size[d]);
                    let size = number(style, "size", band, 0., 4096.)?;
                    let (x, y, w, h) = if m == Y {
                        (x - size * 0.5, base.min(y), size, (base - y).abs())
                    } else {
                        (base.min(x), y - size * 0.5, (base - x).abs(), size)
                    };
                    let _ = write!(
                        out,
                        r#"<rect x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" fill="{paint}" fill-opacity="{alpha:.3}"/>"#
                    );
                }
                Mark::Point | Mark::Circle => {
                    let radius = (number(style, "size", 60., 0., 4096.)? / PI).sqrt();
                    let fill = if flag(style, "filled", layer.mark == Mark::Circle)? {
                        paint
                    } else {
                        "none"
                    };
                    let _ = write!(
                        out,
                        r#"<circle cx="{x:.2}" cy="{y:.2}" r="{radius:.2}" stroke="{paint}" fill="{fill}" stroke-opacity="{alpha:.3}" fill-opacity="{alpha:.3}"/>"#
                    );
                }
                Mark::Text => {
                    let c = layer.channels[TEXT]?;
                    let text = row.cells[TEXT].label(
                        c.kind,
                        c.unit.unwrap_or_default(),
                        c.def["format"].as_str(),
                    )?;
                    let size = number(style, "fontSize", 12., 1., 96.)?;
                    let dx = number(style, "dx", 0., -4096., 4096.)?;
                    let dy = number(style, "dy", 0., -4096., 4096.)?;
                    let anchor = match style.get("align").map_or(Some("center"), Value::as_str)? {
                        "left" => "start",
                        "right" => "end",
                        "center" => "middle",
                        _ => return None,
                    };
                    let offset = match style
                        .get("baseline")
                        .map_or(Some("middle"), Value::as_str)?
                    {
                        "top" => 0.85,
                        "middle" => 0.35,
                        "bottom" => -0.15,
                        "alphabetic" => 0.,
                        _ => return None,
                    };
                    let _ = write!(
                        out,
                        r#"<g fill="{paint}" fill-opacity="{alpha:.3}" font-size="{size:.2}">"#
                    );
                    label(out, x + dx, y + dy + offset * size, &text, anchor, 0.);
                    out.push_str("</g>");
                }
                _ => return None,
            }
            if out.len() > MAX_SVG_BYTES {
                return None;
            }
        }
        Some(())
    }

    fn paths(&self, layer: &Layer<'_>, out: &mut String) -> Option<()> {
        let m = layer.measure;
        let d = 1 - m;
        let mut series = BTreeMap::new();
        for row in &layer.rows {
            series
                .entry(row.series())
                .or_insert_with(Vec::new)
                .push((row, self.position(row)?));
        }
        let width = number(layer.style, "strokeWidth", 2., 0., 64.)?;
        let points = flag(layer.style, "point", false)?;
        let mut stacked_dimension: Option<Vec<_>> = None;
        for (_, mut path) in series {
            if let Some(order) = layer.channels[ORDER] {
                path.sort_by_key(|(row, _)| row.cells[ORDER]);
                if order.def["sort"] == "descending" {
                    path.reverse();
                }
            } else {
                path.sort_by(|(_, a), (_, b)| a[d].total_cmp(&b[d]));
            }
            let (paint, alpha) = self.paint(layer, path[0].0)?;
            let mut command = 'M';
            out.push_str(r#"<path d=""#);
            for (_, [x, y]) in &path {
                let _ = write!(out, "{command}{x:.2} {y:.2}");
                command = 'L';
            }
            if layer.mark == Mark::Area {
                if path[0].0.base.is_some() {
                    // Missing groups would require Vega's imputation transform. Never
                    // join across them and show a different stacked total instead.
                    let dimension = path.iter().map(|(row, _)| row.cells[d]);
                    if let Some(previous) = &stacked_dimension {
                        if !dimension.eq(previous.iter().copied()) {
                            return None;
                        }
                    } else {
                        let first: Vec<_> = dimension.collect();
                        if first.windows(2).any(|w| w[0] == w[1]) {
                            return None;
                        }
                        stacked_dimension = Some(first);
                    }
                }
                for (row, pos) in path.iter().rev() {
                    let mut base = *pos;
                    base[m] = self.base(row, m)?;
                    let _ = write!(out, "L{:.2} {:.2}", base[X], base[Y]);
                }
                let _ = write!(out, r#"Z" fill="{paint}" fill-opacity="{alpha:.3}"/>"#);
            } else {
                let _ = write!(
                    out,
                    r#"" fill="none" stroke="{paint}" stroke-width="{width:.2}" stroke-linejoin="round" stroke-opacity="{alpha:.3}"/>"#
                );
            }
            if points {
                for (_, [x, y]) in path {
                    let _ = write!(
                        out,
                        r#"<circle cx="{x:.2}" cy="{y:.2}" r="3.5" fill="{paint}" fill-opacity="{alpha:.3}"/>"#
                    );
                }
            }
        }
        Some(())
    }

    fn arcs(&self, layer: &Layer<'_>, out: &mut String) -> Option<()> {
        let (cx, cy) = (self.size[X] / 2., self.size[Y] / 2.);
        let limit = cx.min(cy);
        let style = layer.style;
        let inner = number(style, "innerRadius", 0., 0., limit)?;
        let outer = number(
            style,
            "outerRadius",
            number(style, "radius", limit, 0., limit)?,
            0.,
            limit,
        )?;
        if inner >= outer || style.get("radius").is_some() && style.get("outerRadius").is_some() {
            return None;
        }
        let mut total = 0.;
        for row in &layer.rows {
            let n = row.cells[THETA].number()?;
            if n < 0. {
                return None;
            }
            total += n;
        }
        if total == 0. || !total.is_finite() {
            return None;
        }
        let xy = |r: f64, angle: f64| (cx + r * angle.sin(), cy - r * angle.cos());
        let mut start = 0.;
        let mut slices: Vec<_> = layer.rows.iter().collect();
        if let Some(order) = layer.channels[ORDER] {
            slices.sort_by_key(|row| row.cells[ORDER]);
            if order.def["sort"] == "descending" {
                slices.reverse();
            }
        } else {
            slices.sort_by_key(|row| std::cmp::Reverse(row.series()));
        }
        for row in slices {
            let n = row.cells[THETA].number()?;
            if n == 0. {
                continue;
            }
            let (paint, alpha) = self.paint(layer, row)?;
            let end = start + n / total * TAU;
            let mid = (start + end) * 0.5;
            // Two half-arcs also represent a single category filling the whole circle.
            let (x, y) = xy(outer, start);
            let (mx, my) = xy(outer, mid);
            let (ex, ey) = xy(outer, end);
            let _ = write!(
                out,
                r#"<path d="M{x:.3} {y:.3}A{outer:.3} {outer:.3} 0 0 1 {mx:.3} {my:.3}A{outer:.3} {outer:.3} 0 0 1 {ex:.3} {ey:.3}"#
            );
            if inner == 0. {
                let _ = write!(out, "L{cx:.3} {cy:.3}");
            } else {
                let (x, y) = xy(inner, end);
                let (mx, my) = xy(inner, mid);
                let (ex, ey) = xy(inner, start);
                let _ = write!(
                    out,
                    "L{x:.3} {y:.3}A{inner:.3} {inner:.3} 0 0 0 {mx:.3} {my:.3}A{inner:.3} {inner:.3} 0 0 0 {ex:.3} {ey:.3}"
                );
            }
            let _ = write!(out, r#"Z" fill="{paint}" fill-opacity="{alpha:.3}"/>"#);
            start = end;
        }
        Some(())
    }
}
