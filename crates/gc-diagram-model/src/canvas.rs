//! JSON Canvas 1.0. Keep extension values as raw JSON (even numbers outside f64's
//! precision), and resolve edge endpoints once, when accepting a new document.
use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;
use serde_json::{Map, Value, value::RawValue};

pub mod geometry;
mod merge;

const MAX_BYTES: usize = 2 * 1024 * 1024;
// Keep the far corner of any card exactly representable in single-precision scene coordinates.
const LIMIT: i32 = 1 << 23;

type Extras = BTreeMap<String, Box<RawValue>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub fn encloses(self, other: Self) -> bool {
        self.x <= other.x
            && self.y <= other.y
            && self.x + self.width >= other.x + other.width
            && self.y + self.height >= other.y + other.height
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    #[serde(flatten)]
    values: Map<String, Value>,
    #[serde(flatten)]
    extra: Extras,
}

impl PartialEq for Item {
    fn eq(&self, other: &Self) -> bool {
        self.values == other.values
            && self.extra.len() == other.extra.len()
            && self
                .extra
                .iter()
                .zip(&other.extra)
                .all(|((a, v), (b, w))| a == b && v.get() == w.get())
    }
}

impl Item {
    /// A string field, empty when the optional attribute was omitted.
    pub fn text(&self, name: &str) -> &str {
        self.values.get(name).and_then(Value::as_str).unwrap_or("")
    }

    pub fn caption(&self) -> &str {
        self.text(match self.text("type") {
            "text" => "text",
            "link" => "url",
            "file" => "file",
            _ => "label",
        })
    }

    fn parse(fields: Extras, node: bool) -> Result<Self, String> {
        let mut item = Self {
            values: Map::new(),
            extra: fields,
        };
        item.recognize(node)?;
        Ok(item)
    }

    // A name from a different node kind can itself be an extension: for example
    // a text card's `background` need not be a string. Do not reinterpret its JSON.
    fn recognize(&mut self, node: bool) -> Result<(), String> {
        let common: &[&str] = if node {
            &["id", "type", "color", "x", "y", "width", "height"]
        } else {
            &[
                "id", "color", "label", "fromNode", "toNode", "fromEnd", "toEnd", "fromSide",
                "toSide",
            ]
        };
        self.extract(common)?;
        if node {
            let specific: &[&str] = match self.text("type") {
                "text" => &["text"],
                "file" => &["file", "subpath"],
                "group" => &["label", "background", "backgroundStyle"],
                "link" => &["url"],
                _ => &[],
            };
            self.extract(specific)?;
        }
        Ok(())
    }

    fn extract(&mut self, keys: &[&str]) -> Result<(), String> {
        for &name in keys {
            if let Some((key, raw)) = self.extra.remove_entry(name) {
                self.values.insert(
                    key,
                    serde_json::from_str(raw.get()).map_err(|e| e.to_string())?,
                );
            }
        }
        Ok(())
    }

    fn required(&self, name: &str) -> Result<&str, String> {
        self.values
            .get(name)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("{name} must be a string"))
    }

    fn optional(&self, name: &str, choices: &[&str]) -> Result<(), String> {
        if self.values.contains_key(name) {
            let value = self.required(name)?;
            if !choices.is_empty() && !choices.contains(&value) {
                return Err(format!("{name} must be one of {}", choices.join(", ")));
            }
        }
        Ok(())
    }

    fn id_and_color(&self) -> Result<&str, String> {
        let id = self.required("id")?;
        if id.is_empty() {
            return Err("empty id".into());
        }
        if self.values.contains_key("color") {
            let color = self.required("color")?;
            if !matches!(color, "1" | "2" | "3" | "4" | "5" | "6")
                && !color.strip_prefix('#').is_some_and(|hex| {
                    matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())
                })
            {
                return Err("color must be a hex color or preset 1–6".into());
            }
        }
        Ok(id)
    }

    fn node_rect(&self) -> Result<Rect, String> {
        match self.required("type")? {
            "text" => {
                self.required("text")?;
            }
            "file" => {
                self.required("file")?;
                if self.values.contains_key("subpath")
                    && !self.required("subpath")?.starts_with('#')
                {
                    return Err("subpath must start with #".into());
                }
            }
            "link" => {
                self.required("url")?;
            }
            "group" => {
                self.optional("label", &[])?;
                self.optional("background", &[])?;
                self.optional("backgroundStyle", &["cover", "ratio", "repeat"])?;
            }
            _ => return Err("unknown node type".into()),
        }
        let number = |key: &str, min: i32| {
            self.values
                .get(key)
                .and_then(Value::as_i64)
                .and_then(|n| i32::try_from(n).ok())
                .filter(|n| (min..=LIMIT).contains(n))
                .ok_or_else(|| format!("{key} must be an integer between {min} and {LIMIT}"))
        };
        Ok(Rect {
            x: number("x", -LIMIT)?,
            y: number("y", -LIMIT)?,
            width: number("width", 1)?,
            height: number("height", 1)?,
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Canvas {
    #[serde(skip_serializing_if = "Option::is_none")]
    nodes: Option<Vec<Item>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    edges: Option<Vec<Item>>,
    #[serde(flatten)]
    extra: Extras,
    #[serde(skip)]
    rects: Vec<Rect>,
    #[serde(skip)]
    endpoints: Vec<(usize, usize)>,
}

impl Canvas {
    pub fn parse(source: &str) -> Result<Self, String> {
        if source.len() > MAX_BYTES {
            return Err("Canvas exceeds 2 MiB".into());
        }
        let mut root: BTreeMap<String, &RawValue> =
            serde_json::from_str(source).map_err(|e| e.to_string())?;
        let mut items = |name: &str, node| -> Result<Option<Vec<Item>>, String> {
            let Some(raw) = root.remove(name) else {
                return Ok(None);
            };
            let list: Vec<Extras> =
                serde_json::from_str(raw.get()).map_err(|e| format!("{name}: {e}"))?;
            if list.len() > if node { 4096 } else { 8192 } {
                return Err(format!("too many {name}"));
            }
            list.into_iter()
                .map(|fields| Item::parse(fields, node))
                .collect::<Result<_, _>>()
                .map(Some)
        };
        Self {
            nodes: items("nodes", true)?,
            edges: items("edges", false)?,
            extra: root.into_iter().map(|(k, v)| (k, v.to_owned())).collect(),
            rects: Vec::new(),
            endpoints: Vec::new(),
        }
        .indexed()
    }

    pub fn nodes(&self) -> &[Item] {
        self.nodes.as_deref().unwrap_or_default()
    }
    pub fn edges(&self) -> &[Item] {
        self.edges.as_deref().unwrap_or_default()
    }
    pub fn rects(&self) -> &[Rect] {
        &self.rects
    }
    pub fn endpoints(&self) -> &[(usize, usize)] {
        &self.endpoints
    }

    fn indexed(mut self) -> Result<Self, String> {
        if self.nodes().len() > 4096 || self.edges().len() > 8192 {
            return Err("Canvas exceeds 4096 nodes or 8192 edges".into());
        }
        let mut ids = HashMap::new();
        self.rects.clear();
        for (i, node) in self.nodes.as_deref().unwrap_or_default().iter().enumerate() {
            let id = node
                .id_and_color()
                .map_err(|e| format!("nodes[{i}]: {e}"))?;
            if ids.insert(id, i).is_some() {
                return Err(format!("nodes[{i}]: duplicate id"));
            }
            self.rects
                .push(node.node_rect().map_err(|e| format!("nodes[{i}]: {e}"))?);
        }
        let mut edge_ids = HashSet::new();
        self.endpoints.clear();
        for (i, edge) in self.edges.as_deref().unwrap_or_default().iter().enumerate() {
            let validate = || {
                for key in ["fromSide", "toSide"] {
                    edge.optional(key, &["top", "right", "bottom", "left"])?;
                }
                for key in ["fromEnd", "toEnd"] {
                    edge.optional(key, &["none", "arrow"])?;
                }
                edge.optional("label", &[])?;
                let index = |key| {
                    ids.get(edge.required(key)?)
                        .copied()
                        .ok_or_else(|| format!("{key} references a missing node"))
                };
                Ok::<_, String>((index("fromNode")?, index("toNode")?))
            };
            if !edge_ids.insert(
                edge.id_and_color()
                    .map_err(|e| format!("edges[{i}]: {e}"))?,
            ) {
                return Err(format!("edges[{i}]: duplicate id"));
            }
            self.endpoints
                .push(validate().map_err(|e| format!("edges[{i}]: {e}"))?);
        }
        Ok(self)
    }

    pub fn json(&self) -> Result<String, String> {
        let source = serde_json::to_string(self).map_err(|e| e.to_string())?;
        if source.len() > MAX_BYTES {
            return Err("Canvas exceeds 2 MiB".into());
        }
        Ok(source)
    }

    /// Apply a drag or group translation as one mutation, retaining array (z) order.
    pub fn reframe(mut self, rects: &[Rect]) -> Result<Self, String> {
        if rects.len() != self.rects.len() {
            return Err("Canvas changed during drag".into());
        }
        for ((item, before), rect) in self
            .nodes
            .as_mut()
            .into_iter()
            .flatten()
            .zip(&self.rects)
            .zip(rects)
        {
            if before == rect {
                continue;
            }
            for (key, n) in [
                ("x", rect.x),
                ("y", rect.y),
                ("width", rect.width),
                ("height", rect.height),
            ] {
                item.values[key] = n.into();
            }
        }
        self.indexed()
    }

    /// Upserts merge fields by id. A null optional Canvas attribute clears that attribute;
    /// an omitted field (including extension data) always survives. New groups go behind cards.
    pub fn edit(mut self, operation: &Value) -> Result<Self, String> {
        let (node, upsert) = match operation["op"].as_str() {
            Some("upsert_node") => (true, true),
            Some("remove_node") => (true, false),
            Some("upsert_edge") => (false, true),
            Some("remove_edge") => (false, false),
            _ => return Err("unknown Canvas operation".into()),
        };
        let key = if node { "node" } else { "edge" };
        let patch = if upsert { &operation[key] } else { operation };
        let id = patch["id"]
            .as_str()
            .ok_or_else(|| format!("missing {key} id"))?;
        let items = if node {
            &mut self.nodes
        } else {
            &mut self.edges
        }
        .get_or_insert_with(Vec::new);
        let position = items.iter().position(|item| item.text("id") == id);
        if upsert {
            let target = match position {
                Some(i) => &mut items[i],
                None => {
                    let i = if node && patch["type"] == "group" {
                        0
                    } else {
                        items.len()
                    };
                    items.insert(
                        i,
                        Item {
                            values: Map::new(),
                            extra: Extras::new(),
                        },
                    );
                    &mut items[i]
                }
            };
            for (name, value) in patch.as_object().ok_or("expected an object")? {
                target.extra.remove(name);
                if value.is_null()
                    && matches!(
                        name.as_str(),
                        "color"
                            | "label"
                            | "background"
                            | "backgroundStyle"
                            | "subpath"
                            | "fromSide"
                            | "toSide"
                            | "fromEnd"
                            | "toEnd"
                    )
                {
                    target.values.remove(name);
                } else {
                    target.values.insert(name.clone(), value.clone());
                }
            }
            if node && patch.get("type").is_some() {
                target.recognize(true)?;
            }
        } else {
            items.remove(position.ok_or_else(|| format!("no such {key}"))?);
            if node && let Some(edges) = &mut self.edges {
                edges.retain(|e| e.text("fromNode") != id && e.text("toNode") != id);
            }
        }
        self.indexed()
    }
}

pub fn validate(source: &str) -> Result<(), String> {
    Canvas::parse(source).map(|_| ())
}

pub fn apply(source: &str, operation: &Value) -> Result<String, String> {
    Canvas::parse(source)?.edit(operation)?.json()
}

/// Never hand untrusted link-card schemes, credentials or control characters to the system.
pub fn web_link(raw: &str) -> Option<String> {
    if raw.chars().any(char::is_control) {
        return None;
    }
    let url = url::Url::parse(raw).ok()?;
    (matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none())
    .then(|| url.into())
}

#[cfg(test)]
mod tests;
