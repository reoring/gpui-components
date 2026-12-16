//! Excalidraw v2 scenes. Only the drawable subset is projected into geometry;
//! the original objects, including files, unknown elements and tombstones, stay
//! opaque. Never resolve a URL, file, link or embedded payload from a drawing.

mod shape;
pub use shape::{FillStyle, Kind, Rect, Shape};

use crate::Vec2 as Point;
use serde_json::{Value, json};
use std::collections::HashSet;

const MAX_BYTES: usize = 2 * 1024 * 1024;
const MAX_ELEMENTS: usize = 4096;
const MAX_POINTS: usize = 65_536;
const MAX_TEXT: usize = 32 * 1024;
const MAX_FONT: f32 = 512.;
// Renderers expand dashed strokes into a number of segments proportional
// to the stroke length, independent of document bytes or viewport size.
pub const MAX_DASHED_LENGTH: f32 = 250_000.;
const LIMIT: f32 = 1_000_000.;

pub fn validate(source: &str) -> Result<(), String> {
    Scene::parse(source).map(|_| ())
}

/// Straight-alpha RGBA, in file order. Only literal colours reach either painter.
pub fn color(value: &str) -> Option<u32> {
    let value = value.trim();
    if value == "transparent" {
        return Some(0);
    }
    let hex = value.strip_prefix('#')?;
    if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        3 | 4 => {
            let rgba = if hex.len() == 3 { n * 16 + 15 } else { n };
            Some((0..4).fold(0, |rgb, i| {
                rgb | ((((rgba >> (i * 4)) & 15) * 17) << (i * 8))
            }))
        }
        6 => Some(n << 8 | 255),
        8 => Some(n),
        _ => None,
    }
}

pub fn color_string(color: u32) -> String {
    if color == 0 {
        "transparent".into()
    } else if color & 255 == 255 {
        format!("#{:06x}", color >> 8)
    } else {
        format!("#{color:08x}")
    }
}

pub struct Scene {
    raw: Value,
    slots: Vec<usize>,
    shapes: Vec<Shape>,
    pub background: u32,
    pub unsupported: usize,
}

pub enum Edit {
    Insert(Shape),
    Replace(usize, Shape),
    Delete(usize),
}

impl Scene {
    pub fn parse(source: &str) -> Result<Self, String> {
        if source.len() > MAX_BYTES {
            return Err("Drawing exceeds 2 MiB".into());
        }
        let mut raw: Value =
            serde_json::from_str(source).map_err(|e| format!("Invalid Excalidraw JSON: {e}"))?;
        if raw.get("type").is_some_and(|v| v != "excalidraw")
            || raw
                .get("appState")
                .is_some_and(|v| !v.is_object() && !v.is_null())
            || raw
                .get("files")
                .is_some_and(|v| !v.is_object() && !v.is_null())
        {
            return Err("Expected an Excalidraw scene".into());
        }
        if let Some(root) = raw.as_object_mut() {
            root.entry("type").or_insert_with(|| "excalidraw".into());
            root.entry("version").or_insert_with(|| 2.into());
            root.entry("appState").or_insert_with(|| json!({}));
            root.entry("files").or_insert_with(|| json!({}));
        }
        let elements = raw["elements"]
            .as_array()
            .ok_or("Expected an Excalidraw elements array")?;
        if elements.len() > MAX_ELEMENTS {
            return Err("Too many drawing elements".into());
        }
        let background = read_color(&raw["appState"], "viewBackgroundColor", 0xffffffff)?;
        let mut shapes = Vec::with_capacity(elements.len());
        let mut slots = Vec::with_capacity(elements.len());
        let mut ids = HashSet::with_capacity(elements.len());
        let mut unsupported = 0;
        let mut points = 0;
        let mut dashed = 0.;
        for (slot, element) in elements.iter().enumerate() {
            if let Some(id) = element.get("id") {
                let id = id
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or("Invalid drawing element ID")?;
                if !ids.insert(id) {
                    return Err("Duplicate drawing element ID".into());
                }
            }
            if element["isDeleted"] == true {
                continue;
            }
            let Some(kind) = kind(element)? else {
                unsupported += 1;
                continue;
            };
            let shape = read_shape(element, kind)
                .map_err(|e| format!("Drawing element {}: {e}", slot + 1))?;
            points += shape.points.len();
            if points > MAX_POINTS {
                return Err("Too many drawing points".into());
            }
            dashed += shape.dashed_length();
            if dashed > MAX_DASHED_LENGTH {
                return Err("Too many drawing dashes".into());
            }
            shapes.push(shape);
            slots.push(slot);
        }
        Ok(Self {
            raw,
            slots,
            shapes,
            background,
            unsupported,
        })
    }

    pub fn shapes(&self) -> &[Shape] {
        &self.shapes
    }

    pub fn id(&self, index: usize) -> Option<&str> {
        self.raw["elements"][*self.slots.get(index)?]["id"].as_str()
    }

    pub fn bounds(&self) -> Option<Rect> {
        self.shapes.iter().map(Shape::bounds).reduce(|mut a, b| {
            a.include(b.min);
            a.include(b.max);
            a
        })
    }

    pub fn hit(&self, point: Point, slop: f32) -> Option<usize> {
        self.shapes
            .iter()
            .rposition(|s| !s.locked && s.hit(point, slop))
    }

    /// Serialize just one logical change, using `id_prefix` for newly inserted
    /// elements. The closure writes with the caller's original bytes as the
    /// precondition. Roll back on conflict or I/O error; the scene the UI
    /// displays always matches its last successful write.
    pub fn save(
        &mut self,
        edit: Edit,
        now_ms: u64,
        id_prefix: &str,
        write: impl FnOnce(&str) -> Result<(), String>,
    ) -> Result<String, String> {
        let (index, draft) = match edit {
            Edit::Insert(shape) => (None, Some(shape)),
            Edit::Replace(index, shape) => (Some(index), Some(shape)),
            Edit::Delete(index) => (Some(index), None),
        };
        let elements = self.raw["elements"]
            .as_array_mut()
            .expect("parsed elements");
        let mut updates = Vec::new();
        let mut next = if let Some(i) = index {
            let old = self.shapes.get(i).ok_or("Select a shape first")?;
            if old.locked {
                return Err("This element is locked".into());
            }
            let slot = self.slots[i];
            let raw = &elements[slot];
            let mut next = raw.clone();
            if let Some(shape) = &draft {
                if old.kind != shape.kind {
                    return Err("Cannot change element type".into());
                }
                if old == shape {
                    return Err("The element has not changed".into());
                }
                patch(&mut next, shape, Some(old));
            } else {
                next["isDeleted"] = true.into();
                if let Some(id) = raw["id"].as_str() {
                    for (n, entry) in elements.iter().enumerate() {
                        if n != slot
                            && let Some(clean) = detached(entry, id, now_ms)
                        {
                            updates.push((n, clean));
                        }
                    }
                }
            }
            next
        } else {
            if elements.len() >= MAX_ELEMENTS {
                return Err("Too many drawing elements".into());
            }
            let shape = draft.as_ref().expect("insertion has a shape");
            let mut next = new_element(shape, elements, now_ms, id_prefix);
            patch(&mut next, shape, None);
            next
        };
        bump(&mut next, now_ms);
        // Keep the projection identical to reopening the exact output, including
        // Excalidraw defaults and any coordinates rounded during serialization.
        let draft = draft
            .map(|shape| read_shape(&next, shape.kind))
            .transpose()?;
        if let Some(shape) = &draft {
            let others: usize = self
                .shapes
                .iter()
                .enumerate()
                .filter(|(i, _)| Some(*i) != index)
                .map(|(_, s)| s.points.len())
                .sum();
            if others + shape.points.len() > MAX_POINTS {
                return Err("Too many drawing points".into());
            }
            let dashed: f32 = self
                .shapes
                .iter()
                .enumerate()
                .filter(|(i, _)| Some(*i) != index)
                .map(|(_, s)| s.dashed_length())
                .sum();
            if dashed + shape.dashed_length() > MAX_DASHED_LENGTH {
                return Err("Too many drawing dashes".into());
            }
        }
        let slot = index.map_or(elements.len(), |i| self.slots[i]);
        if index.is_some() {
            updates.push((slot, next));
        } else {
            elements.push(next);
        }
        for (n, value) in &mut updates {
            std::mem::swap(&mut elements[*n], value);
        }
        let saved = serde_json::to_string(&self.raw)
            .map_err(|e| e.to_string())
            .and_then(|source| {
                if source.len() > MAX_BYTES {
                    return Err("Drawing exceeds 2 MiB".into());
                }
                write(&source)?;
                Ok(source)
            });
        if saved.is_err() {
            let elements = self.raw["elements"]
                .as_array_mut()
                .expect("parsed elements");
            if index.is_none() {
                elements.pop();
            }
            for (n, value) in updates {
                elements[n] = value;
            }
        } else {
            match (index, draft) {
                (None, Some(shape)) => {
                    self.shapes.push(shape);
                    self.slots.push(slot);
                }
                (Some(i), Some(shape)) => self.shapes[i] = shape,
                (Some(i), None) => {
                    self.shapes.remove(i);
                    self.slots.remove(i);
                }
                (None, None) => unreachable!(),
            }
        }
        saved
    }
}

fn kind(element: &Value) -> Result<Option<Kind>, String> {
    Ok(Some(
        match element["type"]
            .as_str()
            .ok_or("Drawing element missing type")?
        {
            "rectangle" => Kind::Rectangle,
            "diamond" => Kind::Diamond,
            "ellipse" => Kind::Ellipse,
            "text" => Kind::Text,
            "line" => Kind::Line,
            "arrow" => Kind::Arrow,
            "freedraw" | "draw" => Kind::Freedraw,
            _ => return Ok(None),
        },
    ))
}

fn coordinate(v: &Value) -> Result<f32, String> {
    v.as_f64()
        .map(|n| n as f32)
        .filter(|n| n.abs() <= LIMIT)
        .ok_or_else(|| "Invalid coordinate".into())
}

fn read_color(raw: &Value, key: &str, fallback: u32) -> Result<u32, String> {
    match raw.get(key) {
        None => Ok(fallback),
        Some(value) => value
            .as_str()
            .and_then(color)
            .ok_or_else(|| format!("Invalid {key}: expected hex or transparent")),
    }
}

fn read_shape(raw: &Value, kind: Kind) -> Result<Shape, String> {
    let number = |key: &str, fallback| raw.get(key).map_or(Ok(fallback), coordinate);
    let mut s = Shape::new(
        kind,
        Point::new(coordinate(&raw["x"])?, coordinate(&raw["y"])?),
    );
    s.stroke = read_color(raw, "strokeColor", s.stroke)?;
    s.fill = read_color(raw, "backgroundColor", s.fill)?;
    s.angle = number("angle", 0.)?;
    s.width = number("strokeWidth", s.width)?.clamp(0., 128.);
    s.opacity = number("opacity", 100.)?.clamp(0., 100.) / 100.;
    s.locked = raw["locked"] == true;
    s.rounded = raw["roundness"].is_object() || raw["strokeSharpness"] == "round";
    s.radius = if raw["roundness"]["type"] == 3 {
        Some(
            raw["roundness"]
                .get("value")
                .filter(|v| !v.is_null())
                .map_or(Ok(32.), coordinate)?
                .max(0.),
        )
    } else {
        None
    };
    s.seed = raw["seed"].as_i64().unwrap_or(1) as u32;
    s.roughness = number("roughness", 0.)?.clamp(0., 3.);
    s.fill_style = match raw["fillStyle"].as_str() {
        Some("hachure") => FillStyle::Hachure,
        Some("cross-hatch") => FillStyle::CrossHatch,
        _ => FillStyle::Solid,
    };
    s.dash = match raw["strokeStyle"].as_str() {
        _ if matches!(kind, Kind::Freedraw | Kind::Text) => None,
        Some("dashed") => Some([8., 8. + s.width]),
        Some("dotted") => Some([1.5, 6. + s.width]),
        _ => None,
    };
    if kind.is_path() {
        let points = raw["points"].as_array().ok_or("Missing points")?;
        let min_points = if kind == Kind::Freedraw { 1 } else { 2 };
        if !(min_points..=MAX_POINTS).contains(&points.len()) {
            return Err("Invalid number of points".into());
        }
        s.points.clear();
        s.points.reserve(points.len());
        for p in points {
            let p = Point::new(coordinate(&p[0])?, coordinate(&p[1])?);
            if s.points.is_empty() {
                s.local = Rect::new(p, p);
            } else {
                s.local.include(p);
            }
            s.points.push(p);
        }
        if kind == Kind::Freedraw {
            s.constant_width = raw["strokeOptions"]["variability"] == "constant";
            s.streamline = raw["strokeOptions"]
                .get("streamline")
                .map_or(Ok(0.5), coordinate)?
                .clamp(0., 1.);
            s.simulate_pressure = raw["simulatePressure"].as_bool().unwrap_or(true);
            if let Some(values) = raw["pressures"].as_array() {
                if values.len() > points.len() {
                    return Err("More pressure samples than drawing points".into());
                }
                s.pressures = values
                    .iter()
                    .map(|v| coordinate(v).map(|p| p.clamp(0., 1.)))
                    .collect::<Result<_, _>>()?;
            }
        }
        s.heads[0] = raw["startArrowhead"].is_string();
        if let Some(head) = raw.get("endArrowhead") {
            s.heads[1] = head.is_string();
        }
    } else {
        if kind == Kind::Text {
            s.font_family = raw["fontFamily"]
                .as_u64()
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(s.font_family);
            s.font_size = number("fontSize", s.font_size)?.clamp(1., MAX_FONT);
            s.line_height = number("lineHeight", s.line_height)?.clamp(0.5, 5.);
            s.alignment = match raw["textAlign"].as_str() {
                Some("center") => 0.5,
                Some("right") => 1.,
                _ => 0.,
            };
            s.vertical_alignment = match raw["verticalAlign"].as_str() {
                Some("middle") => 0.5,
                Some("bottom") => 1.,
                _ => 0.,
            };
            let text = raw["text"].as_str().ok_or("Missing text")?;
            if text.len() > MAX_TEXT {
                return Err("Text element too long".into());
            }
            s.set_text(text.into());
        }
        let size = if kind == Kind::Text {
            Point::new(
                number("width", s.local.max.x)?,
                number("height", s.local.max.y)?,
            )
        } else {
            Point::new(coordinate(&raw["width"])?, coordinate(&raw["height"])?)
        };
        if size.x < 0. || size.y < 0. {
            return Err("Negative shape dimensions".into());
        }
        s.local.max = size;
    }
    Ok(s)
}

fn new_element(shape: &Shape, elements: &[Value], now: u64, id_prefix: &str) -> Value {
    let mut serial = elements.len();
    let id = loop {
        let id = format!("{id_prefix}-{now:x}-{serial:x}");
        if !elements.iter().any(|e| e["id"] == id) {
            break id;
        }
        serial += 1;
    };
    let mut value = json!({
        "id":id, "type":shape.kind.name(), "angle":shape.angle,
        "fillStyle":shape.fill_style.name(), "strokeWidth":shape.width,
        "strokeStyle":match shape.dash { None => "solid", Some([n, _]) if n < 2. => "dotted", _ => "dashed" },
        "roughness":shape.roughness, "opacity":(shape.opacity * 100.).round() as u32,
        "groupIds":[], "frameId":null, "roundness":null, "seed":if shape.seed != 0 {shape.seed} else {((now ^ serial as u64) & 0x7fff_ffff) as u32},
        "isDeleted":false, "boundElements":null, "link":null, "locked":false
    });
    if shape.rounded {
        value["roundness"] = match shape.radius {
            Some(radius) => json!({"type":3, "value":radius}),
            None => json!({"type":2}),
        };
    }
    match shape.kind {
        Kind::Line | Kind::Arrow => {
            for key in [
                "startBinding",
                "endBinding",
                "lastCommittedPoint",
                "startArrowhead",
                "endArrowhead",
            ] {
                value[key] = Value::Null;
            }
            if shape.kind == Kind::Arrow {
                value["endArrowhead"] = "arrow".into();
                value["elbowed"] = false.into();
            }
        }
        Kind::Freedraw => {
            value["pressures"] = json!(shape.pressures);
            value["simulatePressure"] = shape.simulate_pressure.into();
            value["strokeOptions"] = json!({
                "variability": if shape.constant_width { "constant" } else { "variable" },
                "streamline": shape.streamline,
            });
            value["lastCommittedPoint"] = Value::Null;
        }
        Kind::Text => {
            value["fontFamily"] = shape.font_family.into();
            value["lineHeight"] = shape.line_height.into();
            value["textAlign"] = if shape.alignment == 0.5 {
                "center"
            } else if shape.alignment == 1. {
                "right"
            } else {
                "left"
            }
            .into();
            value["verticalAlign"] = if shape.vertical_alignment == 0.5 {
                "middle"
            } else if shape.vertical_alignment == 1. {
                "bottom"
            } else {
                "top"
            }
            .into();
            value["autoResize"] = true.into();
            value["containerId"] = Value::Null;
        }
        _ => {}
    }
    value
}

/// Only rewrite changed properties. In particular, moving a shape must not
/// quantize unrelated high-precision coordinates or replace originalText.
fn patch(value: &mut Value, shape: &Shape, old: Option<&Shape>) {
    let size = shape.local.size();
    for (key, current, before) in [
        ("x", shape.origin.x, old.map(|s| s.origin.x)),
        ("y", shape.origin.y, old.map(|s| s.origin.y)),
        ("width", size.x, old.map(|s| s.local.size().x)),
        ("height", size.y, old.map(|s| s.local.size().y)),
    ] {
        if Some(current) != before {
            value[key] = current.into();
        }
    }
    if old.is_none_or(|s| s.stroke != shape.stroke) {
        value["strokeColor"] = color_string(shape.stroke).into();
    }
    if old.is_some_and(|s| s.width != shape.width) {
        value["strokeWidth"] = shape.width.into();
    }
    if old.is_none_or(|s| s.fill != shape.fill) {
        value["backgroundColor"] = color_string(shape.fill).into();
    }
    if shape.kind == Kind::Text {
        if old.is_none_or(|s| s.text != shape.text) {
            value["text"] = shape.text.clone().into();
            value["originalText"] = shape.text.clone().into();
        }
        if old.is_none_or(|s| s.font_size != shape.font_size) {
            value["fontSize"] = shape.font_size.into();
        }
    }
    if shape.kind.is_path() && old.is_none_or(|s| s.points != shape.points) {
        value["points"] = shape.points.iter().map(|p| json!([p.x, p.y])).collect();
    }
}

fn bump(raw: &mut Value, now: u64) {
    let version = raw["version"].as_u64().unwrap_or(0).saturating_add(1);
    raw["version"] = version.into();
    raw["versionNonce"] =
        ((now ^ version ^ raw["seed"].as_u64().unwrap_or(0)) & 0x7fff_ffff).into();
    raw["updated"] = now.into();
}

fn detached(raw: &Value, id: &str, now: u64) -> Option<Value> {
    if raw["isDeleted"] == true {
        return None;
    }
    let mut copy = None;
    for key in ["startBinding", "endBinding"] {
        if raw[key]["elementId"] == id {
            copy.get_or_insert_with(|| raw.clone())[key] = Value::Null;
        }
    }
    if raw["containerId"] == id {
        copy.get_or_insert_with(|| raw.clone())["containerId"] = Value::Null;
    }
    if raw["boundElements"]
        .as_array()
        .is_some_and(|a| a.iter().any(|v| v["id"] == id))
    {
        let list = &mut copy.get_or_insert_with(|| raw.clone())["boundElements"];
        if let Some(list) = list.as_array_mut() {
            list.retain(|v| v["id"] != id);
        }
    }
    if let Some(value) = &mut copy {
        bump(value, now);
    }
    copy
}

#[cfg(test)]
mod tests;
