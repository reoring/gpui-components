//! Static draw.io pages. Parse the model, never an embedded SVG or browser export.
//! The outer XML, inflated URI text and decoded pages all have independent bounds.

mod connectors;
mod labels;
mod shapes;

use std::collections::HashMap;
use std::fmt::Write;

use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::{Decompress, FlushDecompress, Status};
use percent_encoding::percent_decode;
use roxmltree::{Document, Node, ParsingOptions};

use super::{MAX_DEPTH, MAX_NATURAL, MAX_SVG_BYTES, MAX_XML_NODES, MERMAID_FONTS, SVG_NS, escape};

const MAX_SOURCE: usize = 256 * 1024;
const MAX_CELLS: usize = 2048;
const MAX_COORD: f64 = 1_000_000.;
const MARGIN: f64 = 12.;

pub(super) fn svg(source: &str) -> Option<String> {
    if source.len() > MAX_SOURCE {
        return None;
    }
    let doc = xml(source)?;
    let root = doc.root_element();
    let mut pages = Vec::new();
    let mut remaining = MAX_SOURCE;
    let mut bytes = 0;
    let diagrams = if root.has_tag_name("mxfile") {
        root.children()
            .filter(|n| n.has_tag_name("diagram"))
            .take(33)
            .collect::<Vec<_>>()
    } else {
        vec![root]
    };
    if diagrams.len() > 32 {
        return None;
    }
    for node in diagrams {
        let page = if node.has_tag_name("diagram") {
            if let Some(model) = node.children().find(Node::is_element) {
                Page::render(model)?
            } else {
                let text = node.text()?.trim();
                if text.starts_with('<') {
                    Page::render(xml(text)?.root_element())?
                } else {
                    // diagrams.net encodes encodeURIComponent(XML) as a raw DEFLATE
                    // stream, then standard base64. A '+' is not a form space.
                    let encoded = inflate(text, remaining)?;
                    let decoded = percent_decode(&encoded).decode_utf8().ok()?;
                    remaining = remaining.checked_sub(decoded.len())?;
                    Page::render(xml(&decoded)?.root_element())?
                }
            }
        } else {
            Page::render(node)?
        };
        bytes += page.body.len();
        if bytes > MAX_SVG_BYTES {
            return None;
        }
        if !page.body.is_empty() {
            pages.push(page);
        }
    }
    let width = pages
        .iter()
        .map(|p| p.max.x - p.min.x + 2. * MARGIN)
        .fold(0., f64::max)
        .ceil();
    let height = pages
        .iter()
        .map(|p| p.max.y - p.min.y + 2. * MARGIN)
        .sum::<f64>()
        .ceil();
    if width <= 0. || height <= 0. || width.max(height) > f64::from(MAX_NATURAL) {
        return None;
    }
    let mut out = String::with_capacity(bytes + 320);
    write!(out, r#"<svg xmlns="{SVG_NS}" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="Helvetica, Arial, {MERMAID_FONTS}" stroke-linejoin="round">"#).ok()?;
    let mut y = 0.;
    for page in pages {
        let dx = (width - page.max.x - page.min.x) / 2.;
        let dy = y + MARGIN - page.min.y;
        let h = page.max.y - page.min.y + MARGIN * 2.;
        let bottom = (y + h).ceil();
        write!(out, r#"<rect x="0" y="{y}" width="{width}" height="{}" fill="{}"/><g color="black" transform="translate({dx} {dy})">{}</g>"#,
            bottom - y, page.background, page.body).ok()?;
        y += h;
    }
    out.push_str("</svg>");
    (out.len() <= MAX_SVG_BYTES).then_some(out)
}

fn xml(source: &str) -> Option<Document<'_>> {
    Document::parse_with_options(
        source,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: MAX_XML_NODES,
        },
    )
    .ok()
}

fn inflate(text: &str, remaining: usize) -> Option<Vec<u8>> {
    let packed = if text.bytes().any(|c| c.is_ascii_whitespace()) {
        STANDARD
            .decode(
                text.bytes()
                    .filter(|c| !c.is_ascii_whitespace())
                    .collect::<Vec<_>>(),
            )
            .ok()?
    } else {
        STANDARD.decode(text).ok()?
    };
    // A URI escape occupies at most three bytes per decoded byte. Finish must
    // reach the end marker, unlike a reader that can also stop on truncated input.
    let mut uri = Vec::with_capacity(remaining * 3 + 1);
    let mut decoder = Decompress::new(false);
    if decoder
        .decompress_vec(&packed, &mut uri, FlushDecompress::Finish)
        .ok()?
        != Status::StreamEnd
        || decoder.total_in() != packed.len() as u64
        || uri.len() > remaining * 3
        || uri.split(|&b| b == b'%').skip(1).any(|part| {
            part.len() < 2 || !part[0].is_ascii_hexdigit() || !part[1].is_ascii_hexdigit()
        })
    {
        return None;
    }
    Some(uri)
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Point {
    x: f64,
    y: f64,
}

impl Point {
    fn read(node: Node) -> Option<Self> {
        Some(Self {
            x: number(node.attribute("x"), 0.)?,
            y: number(node.attribute("y"), 0.)?,
        })
    }

    fn translated(self, by: Self) -> Self {
        Self {
            x: self.x + by.x,
            y: self.y + by.y,
        }
    }

    fn rotate(self, center: Self, angle: f64) -> Self {
        if angle == 0. {
            return self;
        }
        let (sin, cos) = angle.to_radians().sin_cos();
        let (x, y) = (self.x - center.x, self.y - center.y);
        Self {
            x: center.x + x * cos - y * sin,
            y: center.y + x * sin + y * cos,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Rect {
    pos: Point,
    w: f64,
    h: f64,
}

impl Rect {
    fn at(self, u: f64, v: f64) -> Point {
        Point {
            x: self.pos.x + self.w * u,
            y: self.pos.y + self.h * v,
        }
    }

    fn center(self) -> Point {
        self.at(0.5, 0.5)
    }
}

fn number(raw: Option<&str>, default: f64) -> Option<f64> {
    let Some(raw) = raw else { return Some(default) };
    let value: f64 = raw.trim().parse().ok()?;
    (value.abs() <= MAX_COORD).then_some(value)
}

#[derive(Default)]
struct Style<'a>(HashMap<&'a str, &'a str>);

impl<'a> Style<'a> {
    fn parse(raw: &'a str) -> Option<Self> {
        let mut style = Self::default();
        for field in raw.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            let (key, value) = field.split_once('=').unwrap_or(("shape", field));
            if matches!(key.trim(), "image" | "indicatorImage" | "link") && value.trim() != "none" {
                return None;
            }
            style.0.insert(key.trim(), value.trim());
        }
        Some(style)
    }

    fn get(&self, key: &str) -> &'a str {
        self.0.get(key).copied().unwrap_or_default()
    }

    fn on(&self, key: &str) -> bool {
        matches!(self.get(key), "1" | "true")
    }

    fn num(&self, key: &str, default: f64) -> Option<f64> {
        number(self.0.get(key).copied(), default)
    }

    fn paint(&self, key: &str, default: &'a str) -> Option<&'a str> {
        Self::color(self.get(key), default)
    }

    // Both model attributes and styles are untrusted. Never interpolate a page
    // background or an inherited label colour as raw SVG.
    fn color(color: &'a str, default: &'a str) -> Option<&'a str> {
        match color {
            "" | "default" | "inherit" | "auto" => Some(default),
            "transparent" => Some("none"),
            _ if color.len() <= 24 && color.bytes().all(|b| b.is_ascii_alphabetic()) => Some(color),
            _ if color.strip_prefix('#').is_some_and(|hex| {
                matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())
            }) =>
            {
                Some(color)
            }
            _ => None,
        }
    }

    fn stroke_width(&self) -> Option<f64> {
        Some(self.num("strokeWidth", 1.)?.clamp(0., 32.))
    }

    fn stroke_alpha(&self) -> Option<f64> {
        Some(
            self.num("opacity", 100.)?.clamp(0., 100.)
                * self.num("strokeOpacity", 100.)?.clamp(0., 100.)
                / 10000.,
        )
    }

    fn stroke(&self, out: &mut String) -> Option<()> {
        let color = self.paint("strokeColor", "currentColor")?;
        let width = self.stroke_width()?;
        let opacity = self.stroke_alpha()?;
        write!(
            out,
            r#" stroke="{color}" stroke-width="{width}" stroke-opacity="{opacity}""#
        )
        .ok()?;
        if self.on("dashed") {
            let pattern = self.get("dashPattern");
            let pattern = if pattern.is_empty() { "3 3" } else { pattern };
            out.push_str(" stroke-dasharray=\"");
            for segment in pattern.split_whitespace().take(16) {
                let unit = if self.on("fixDash") {
                    1.
                } else {
                    width.max(1.)
                };
                let length = number(Some(segment), 0.)?.clamp(1., 1000.) * unit;
                write!(out, "{length} ").ok()?;
            }
            out.push('"');
        }
        Some(())
    }
}

struct Cell<'a> {
    node: Node<'a, 'a>,
    style: Style<'a>,
    value: &'a str,
    edge: bool,
    geom: Option<Node<'a, 'a>>,
    offset: Point,
    frame: Rect,
    angle: f64,
    parent: Option<usize>,
    visible: bool,
    depth: usize,
}

type Index<'a> = HashMap<&'a str, usize>;

impl<'a> Cell<'a> {
    fn read(wrapper: Node<'a, 'a>, ids: &mut Index<'a>, index: usize) -> Option<Self> {
        let node = match wrapper.tag_name().name() {
            "mxCell" => wrapper,
            "object" | "UserObject" => wrapper.children().find(|n| n.has_tag_name("mxCell"))?,
            _ => return None,
        };
        if let Some(id) = wrapper.attribute("id").or_else(|| node.attribute("id"))
            && (id.is_empty() || ids.insert(id, index).is_some())
        {
            return None;
        }
        let edge = node.attribute("edge") == Some("1");
        let geom = node.children().find(|n| n.has_tag_name("mxGeometry"));
        let mut frame = Rect::default();
        let mut offset = Point::default();
        if let Some(g) = geom {
            frame.pos = Point::read(g)?;
            frame.w = number(g.attribute("width"), 0.)?;
            frame.h = number(g.attribute("height"), 0.)?;
            if frame.w < 0. || frame.h < 0. {
                return None;
            }
            if let Some(p) = g
                .children()
                .find(|n| n.has_tag_name("mxPoint") && n.attribute("as") == Some("offset"))
            {
                offset = Point::read(p)?;
            }
        } else if node.attribute("vertex") == Some("1") {
            return None;
        }
        let style = Style::parse(node.attribute("style").unwrap_or_default())?;
        let value = wrapper
            .attribute("label")
            .or_else(|| node.attribute("value"))
            .unwrap_or_default();
        if value.len() > 8192 {
            return None;
        }
        Some(Self {
            node,
            edge,
            geom,
            frame,
            offset,
            value,
            angle: style.num("rotation", 0.)? % 360.,
            style,
            parent: None,
            visible: node.attribute("visible") != Some("0"),
            depth: 0,
        })
    }
}

// Children use their parent's local coordinates, not the XML serialization
// order. Resolve once per cell; a cycle must hit the same depth limit as a chain.
fn place(cells: &mut [Cell], i: usize, depth: usize) -> Option<()> {
    if depth > MAX_DEPTH {
        return None;
    }
    if cells[i].depth != 0 {
        return Some(());
    }
    if let Some(p) = cells[i].parent {
        place(cells, p, depth + 1)?;
        let parent = &cells[p];
        let frame = parent.frame;
        let visible = parent.visible && parent.node.attribute("collapsed") != Some("1");
        let level = parent.depth + 1;
        if level > MAX_DEPTH {
            return None;
        }
        if !parent.edge {
            let cell = &mut cells[i];
            let pos = cell.frame.pos;
            cell.frame.pos = if cell.edge {
                frame.pos
            } else if cell
                .geom
                .is_some_and(|g| g.attribute("relative") == Some("1"))
            {
                frame
                    .at(pos.x, pos.y)
                    .translated(std::mem::take(&mut cell.offset))
            } else {
                frame.pos.translated(pos)
            };
        }
        cells[i].visible &= visible;
        cells[i].depth = level;
    } else {
        cells[i].depth = 1;
        if cells[i].edge {
            cells[i].frame.pos = Point::default();
        }
    }
    Some(())
}

struct Page {
    background: String,
    body: String,
    min: Point,
    max: Point,
}

impl Page {
    fn include(&mut self, p: Point) -> Option<()> {
        if !(p.x.abs() <= MAX_COORD && p.y.abs() <= MAX_COORD) {
            return None;
        }
        self.min.x = self.min.x.min(p.x);
        self.min.y = self.min.y.min(p.y);
        self.max.x = self.max.x.max(p.x);
        self.max.y = self.max.y.max(p.y);
        Some(())
    }

    fn bounds(&mut self, rect: Rect, center: Point, angle: f64) -> Option<()> {
        for (x, y) in [(0., 0.), (0., 1.), (1., 1.), (1., 0.)] {
            self.include(rect.at(x, y).rotate(center, angle))?;
        }
        Some(())
    }

    fn render(model: Node) -> Option<Self> {
        if !model.has_tag_name("mxGraphModel") {
            return None;
        }
        let root = model.children().find(|n| n.has_tag_name("root"))?;
        if model.descendants().any(|n| {
            matches!(n.tag_name().name(), "image" | "script" | "foreignObject")
                || n.attributes()
                    .any(|a| matches!(a.name(), "src" | "href" | "link") && !a.value().is_empty())
        }) {
            return None;
        }
        let mut cells = Vec::new();
        let mut ids = Index::new();
        for child in root.children().filter(Node::is_element) {
            if cells.len() >= MAX_CELLS {
                return None;
            }
            cells.push(Cell::read(child, &mut ids, cells.len())?);
        }
        for cell in &mut cells {
            if let Some(parent) = cell.node.attribute("parent") {
                cell.parent = Some(*ids.get(parent)?);
            }
        }
        // draw.io stores separately editable edge labels as child vertices.
        // Their text defaults come from the connector, not a vertex's 12px default.
        for i in 0..cells.len() {
            place(&mut cells, i, 0)?;
            if cells[i].style.on("inheritText")
                && let Some(p) = cells[i].parent.filter(|&p| cells[p].edge)
            {
                for key in [
                    "fontSize",
                    "fontColor",
                    "fontStyle",
                    "textOpacity",
                    "labelPadding",
                    "defaultLabelBackgroundColor",
                    "labelBackgroundColor",
                ] {
                    if let Some(value) = cells[p].style.0.get(key).copied() {
                        cells[i].style.0.entry(key).or_insert(value);
                    }
                }
            }
        }
        let mut paths = HashMap::new();
        for (i, cell) in cells
            .iter()
            .enumerate()
            .filter(|(_, c)| c.edge && c.visible)
        {
            if let Some(path) = connectors::route(cell, &cells, &ids)? {
                paths.insert(i, path);
            }
        }
        let mut page = Page {
            background: Style::color(model.attribute("background").unwrap_or_default(), "white")?
                .to_owned(),
            body: String::new(),
            min: Point {
                x: MAX_COORD,
                y: MAX_COORD,
            },
            max: Point {
                x: -MAX_COORD,
                y: -MAX_COORD,
            },
        };
        // Keep labels above all connector strokes, including edges that follow
        // the label's mxCell in the file. Preserve z-order among ordinary cells.
        for (i, cell) in cells.iter().enumerate().filter(|(_, c)| c.visible) {
            if let Some(path) = paths.get(&i) {
                page.connector(cell, path)?;
            } else if cell.node.attribute("vertex") == Some("1")
                && !cell.parent.is_some_and(|p| cells[p].edge)
            {
                page.vertex(cell)?;
            }
            if page.body.len() > MAX_SVG_BYTES {
                return None;
            }
        }
        for (i, cell) in cells
            .iter()
            .enumerate()
            .filter(|(_, c)| c.visible && !c.value.is_empty())
        {
            let parent = if cell.edge { Some(i) } else { cell.parent };
            if let Some(path) = parent.and_then(|p| paths.get(&p)) {
                page.edge_label(cell, path)?;
                if page.body.len() > MAX_SVG_BYTES {
                    return None;
                }
            }
        }
        Some(page)
    }
}

#[cfg(test)]
mod tests;
