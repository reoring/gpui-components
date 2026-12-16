//! Static, offline subset of Vega-Lite. A spec is either understood in full or left as
//! editable source; in particular there is no expression engine or data loader. Each
//! layer aggregates its own rows before the layers contribute to shared scale domains.

mod data;
mod draw;
mod scale;
mod value;

#[cfg(test)]
mod tests;

use serde_json::Value;

use data::{Channel, Row};
use scale::Scale;
use value::{Cell, Kind};

const X: usize = 0;
const Y: usize = 1;
const COLOR: usize = 2;
const DETAIL: usize = 3;
const THETA: usize = 4;
const TEXT: usize = 5;
const ORDER: usize = 6;
const CHANNELS: [&str; 7] = ["x", "y", "color", "detail", "theta", "text", "order"];

fn keys(object: &Value, allowed: &[&str]) -> Option<()> {
    object
        .as_object()?
        .keys()
        .all(|k| allowed.contains(&k.as_str()))
        .then_some(())
}

fn number(object: &Value, key: &str, default: f64, min: f64, max: f64) -> Option<f64> {
    let value = object.get(key).map_or(Some(default), Value::as_f64)?;
    (min..=max).contains(&value).then_some(value)
}

fn flag(object: &Value, key: &str, default: bool) -> Option<bool> {
    object.get(key).map_or(Some(default), Value::as_bool)
}

fn color(value: &Value) -> Option<&str> {
    let s = value.as_str()?;
    if let Some(hex) = s.strip_prefix('#') {
        (matches!(hex.len(), 3 | 6) && hex.bytes().all(|c| c.is_ascii_hexdigit())).then_some(s)
    } else {
        // CSS named colours only. In particular, never forward paint-server references.
        const NAMED: &[&str] = &[
            "black",
            "white",
            "gray",
            "grey",
            "silver",
            "red",
            "green",
            "blue",
            "yellow",
            "purple",
            "orange",
            "pink",
            "teal",
            "olive",
            "navy",
            "maroon",
            "aqua",
            "lime",
            "fuchsia",
            "brown",
            "gold",
            "coral",
            "steelblue",
            "firebrick",
            "tomato",
            "salmon",
            "lightblue",
            "lightgray",
            "darkgray",
            "darkblue",
            "darkgreen",
            "darkred",
            "orchid",
            "indigo",
            "violet",
            "cyan",
            "magenta",
            "turquoise",
            "royalblue",
            "crimson",
            "seagreen",
            "skyblue",
            "dodgerblue",
            "darkorange",
            "currentColor",
        ];
        NAMED
            .iter()
            .any(|name| s.eq_ignore_ascii_case(name))
            .then_some(s)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    Bar,
    Line,
    Area,
    Point,
    Circle,
    Text,
    Arc,
}

struct Layer<'a> {
    mark: Mark,
    style: &'a Value,
    paint: &'a str,
    channels: [Option<Channel<'a>>; CHANNELS.len()],
    rows: Vec<Row<'a>>,
    measure: usize,
}

fn values(data: &Value) -> Option<&[Value]> {
    keys(data, &["values"])?;
    let rows = data.get("values")?.as_array()?;
    (!rows.is_empty() && rows.len() <= 4096 && rows.iter().all(Value::is_object)).then_some(rows)
}

impl<'a> Layer<'a> {
    fn parse(root: &'a Value, spec: &'a Value, budget: &mut usize) -> Option<Self> {
        let input = values(spec.get("data").or_else(|| root.get("data"))?)?;
        *budget = budget.checked_sub(input.len())?;
        let style = spec.get("mark")?;
        let name = style.as_str().or_else(|| style.get("type")?.as_str())?;
        let mark = match name {
            "bar" => Mark::Bar,
            "line" => Mark::Line,
            "area" => Mark::Area,
            "point" => Mark::Point,
            "circle" => Mark::Circle,
            "arc" => Mark::Arc,
            "text" => Mark::Text,
            _ => return None,
        };
        if let Some(props) = style.as_object() {
            for key in props.keys().map(String::as_str) {
                match key {
                    "type" | "color" | "opacity" => (),
                    "tooltip" if style[key].is_boolean() => (),
                    "size" if matches!(mark, Mark::Bar | Mark::Point | Mark::Circle) => (),
                    "strokeWidth" | "point" if mark == Mark::Line => (),
                    "filled" if mark == Mark::Point => (),
                    "innerRadius" | "outerRadius" | "radius" if mark == Mark::Arc => (),
                    "dx" | "dy" | "fontSize" | "align" | "baseline" if mark == Mark::Text => (),
                    _ => return None,
                }
            }
        }
        if let Some(encoding) = spec.get("encoding") {
            keys(encoding, &CHANNELS)?;
        }
        let mut channels = [None; CHANNELS.len()];
        let mut paint = style.get("color").map_or(Some("var(--accent)"), color)?;
        for (i, name) in CHANNELS.iter().enumerate() {
            let Some(def) = spec
                .get("encoding")
                .and_then(|e| e.get(*name))
                .or_else(|| root.get("encoding")?.get(*name))
            else {
                continue;
            };
            if i == COLOR
                && let Some(value) = def.get("value")
            {
                keys(def, &["value"])?;
                paint = color(value)?;
            } else {
                channels[i] = Some(Channel::parse(def, i, input.first()?)?);
            }
        }
        let kind = |i: usize| channels[i].map(|c| c.kind);
        let measure = if mark == Mark::Arc {
            if kind(X).is_some() || kind(Y).is_some() || kind(THETA) != Some(Kind::Quantity) {
                return None;
            }
            THETA
        } else {
            let (x, y) = (kind(X)?, kind(Y)?);
            if kind(THETA).is_some() {
                return None;
            }
            if y == Kind::Quantity {
                Y
            } else if x == Kind::Quantity {
                X
            } else if matches!(mark, Mark::Bar | Mark::Area) {
                return None;
            } else {
                Y
            }
        };
        if (mark == Mark::Text) != kind(TEXT).is_some()
            || kind(ORDER).is_some() && !matches!(mark, Mark::Arc | Mark::Line | Mark::Area)
            || kind(COLOR) == Some(Kind::Quantity) && matches!(mark, Mark::Line | Mark::Area)
        {
            return None;
        }
        for (i, channel) in channels.iter().enumerate() {
            if channel.is_some_and(|c| c.def.get("stack").is_some())
                && (i != measure || !matches!(mark, Mark::Bar | Mark::Area | Mark::Arc))
            {
                return None;
            }
        }
        let rows = data::rows(input, &mut channels)?;
        let mut layer = Self {
            mark,
            style,
            paint,
            channels,
            rows,
            measure,
        };
        layer.stack()?;
        Some(layer)
    }
}

pub(super) fn svg(source: &str) -> Option<String> {
    if source.len() > 256 * 1024 {
        return None;
    }
    let root: Value = serde_json::from_str(source).ok()?;
    keys(
        &root,
        &[
            "$schema",
            "description",
            "title",
            "width",
            "height",
            "data",
            "encoding",
            "mark",
            "layer",
        ],
    )?;
    if let Some(encoding) = root.get("encoding") {
        keys(encoding, &CHANNELS)?;
    }
    let mut budget = 4096;
    let mut layers = Vec::new();
    if let Some(children) = root.get("layer") {
        if root.get("mark").is_some() || !(1..=8).contains(&children.as_array()?.len()) {
            return None;
        }
        if let Some(data) = root.get("data") {
            values(data)?;
        }
        for child in children.as_array()? {
            keys(child, &["description", "mark", "encoding", "data"])?;
            layers.push(Layer::parse(&root, child, &mut budget)?);
        }
    } else {
        layers.push(Layer::parse(&root, &root, &mut budget)?);
    }
    let radial = layers[0].mark == Mark::Arc;
    if layers
        .iter()
        .any(|layer| (layer.mark == Mark::Arc) != radial)
    {
        return None;
    }
    let width = number(&root, "width", if radial { 300. } else { 460. }, 20., 4096.)?;
    let height = number(
        &root,
        "height",
        if radial { 300. } else { 260. },
        20.,
        4096.,
    )?;
    let title = match root.get("title") {
        None | Some(Value::Null) => "",
        Some(Value::String(text)) => text,
        Some(value) => {
            keys(value, &["text"])?;
            value.get("text")?.as_str()?
        }
    };
    draw::chart(&layers, width, height, title, radial)
}
