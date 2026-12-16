use std::collections::BTreeMap;

use super::value::Unit;
use super::{COLOR, Cell, Channel, Kind, Layer, Mark, Value, X, Y, color, flag, keys, number};

const PALETTE: &[&str] = &[
    "var(--accent)",
    "var(--success)",
    "var(--warning)",
    "var(--error)",
    "var(--muted)",
    "currentColor",
];

#[derive(Clone, Copy)]
enum Transform {
    Linear,
    Log,
    Pow(f64),
}

impl Transform {
    fn forward(self, n: f64) -> Option<f64> {
        let x = match self {
            Self::Linear => n,
            Self::Log => n.ln(),
            Self::Pow(p) => n.signum() * n.abs().powf(p),
        };
        x.is_finite().then_some(x)
    }

    fn inverse(self, x: f64) -> f64 {
        match self {
            Self::Linear => x,
            Self::Log => x.exp(),
            Self::Pow(p) => x.signum() * x.abs().powf(1. / p),
        }
    }
}

enum Domain<'a> {
    Categories(Vec<Cell<'a>>),
    Continuous {
        transform: Transform,
        min: f64,
        max: f64,
        clamp: bool,
    },
}

pub(super) struct Scale<'a> {
    domain: Domain<'a>,
    reverse: bool,
    palette: Vec<&'a str>,
    pub ticks: Vec<(f64, String)>,
    pub title: String,
    pub grid: bool,
    pub angle: Option<f64>,
    pub hidden: bool,
}

// Domains can span the entire finite range. Subtracting the endpoints directly
// overflows for e.g. [-1e308, 1e308]. Preserve precision for narrow domains too.
fn fraction(n: f64, min: f64, max: f64) -> f64 {
    if min == max {
        0.5
    } else if (max - min).is_finite() {
        (n - min) / (max - min)
    } else {
        (n / 2. - min / 2.) / (max / 2. - min / 2.)
    }
}

fn categories<'a>(
    layers: &[Layer<'a>],
    i: usize,
    scale: &'a Value,
    sort: Option<&'a Value>,
) -> Option<Vec<Cell<'a>>> {
    let mut domain = Vec::new();
    let mut scores = BTreeMap::<Cell<'a>, f64>::new();
    let by = match (i, sort.and_then(Value::as_str)) {
        (X, Some("y" | "-y")) => Some(Y),
        (Y, Some("x" | "-x")) => Some(X),
        _ => None,
    };
    for layer in layers.iter().filter(|l| l.channels[i].is_some()) {
        for row in &layer.rows {
            let key = row.cells[i];
            let score = scores.entry(key).or_insert_with(|| {
                domain.push(key);
                0.
            });
            if let Some(opposite) = by {
                *score += row.cells[opposite].number()? - row.base.unwrap_or(0.);
                if !score.is_finite() {
                    return None;
                }
            }
        }
    }
    if domain.len() > 256 {
        return None;
    }
    if let Some(order) = scale
        .get("domain")
        .or_else(|| sort.filter(|v| v.is_array()))
    {
        let list = order.as_array()?;
        if list.len() > 256 {
            return None;
        }
        let mut ordered = Vec::with_capacity(list.len());
        for value in list {
            let key = Cell::read(value, Kind::Category, &mut None)?;
            if ordered.contains(&key) {
                return None;
            }
            ordered.push(key);
        }
        if scale.get("domain").is_some() {
            if !domain.iter().all(|key| ordered.contains(key)) {
                return None;
            }
            domain = ordered;
        } else {
            domain.sort_by_key(|key| {
                ordered
                    .iter()
                    .position(|k| k == key)
                    .unwrap_or(ordered.len())
            });
        }
    } else if let Some(s) = sort {
        if !s.is_null() {
            let order = s.as_str()?;
            if by.is_some() {
                domain.sort_by(|a, b| scores[a].total_cmp(&scores[b]));
            } else if matches!(order, "ascending" | "descending") {
                domain.sort_unstable();
            } else {
                return None;
            }
            if order == "descending" || order.starts_with('-') {
                domain.reverse();
            }
        }
    } else {
        domain.sort_unstable();
    }
    Some(domain)
}

fn continuous<'a>(layers: &[Layer<'a>], i: usize, scale: &Value, kind: Kind) -> Option<Domain<'a>> {
    let ty = scale.get("type").map_or(
        Some(if kind == Kind::Time { "time" } else { "linear" }),
        Value::as_str,
    )?;
    let transform = match (kind, ty) {
        (Kind::Time, "time" | "utc") | (Kind::Quantity, "linear") => Transform::Linear,
        (Kind::Quantity, "sqrt") => Transform::Pow(0.5),
        (Kind::Quantity, "pow") => Transform::Pow(number(scale, "exponent", 1., 0.01, 100.)?),
        (Kind::Quantity, "log") => Transform::Log,
        _ => return None,
    };
    let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
    if let Some(values) = scale.get("domain") {
        let [lo, hi] = values.as_array()?.as_slice() else {
            return None;
        };
        min = Cell::read(lo, kind, &mut None)?.number()?;
        max = Cell::read(hi, kind, &mut None)?.number()?;
        if min == max {
            return None;
        }
    } else {
        for layer in layers.iter().filter(|l| l.channels[i].is_some()) {
            for row in &layer.rows {
                let n = row.cells[i].number()?;
                min = min.min(n);
                max = max.max(n);
                if i == layer.measure
                    && let Some(base) = row.base
                {
                    min = min.min(base);
                    max = max.max(base);
                }
            }
        }
        if flag(
            scale,
            "zero",
            kind == Kind::Quantity && i != COLOR && ty != "log",
        )? {
            if kind == Kind::Time || ty == "log" {
                return None;
            }
            min = min.min(0.);
            max = max.max(0.);
        }
    }
    let low = transform.forward(min)?;
    let high = transform.forward(max)?;
    if low == high && min != max {
        return None;
    }
    Some(Domain::Continuous {
        transform,
        min: low,
        max: high,
        clamp: flag(scale, "clamp", false)?,
    })
}

fn shared<'a>(channels: &[Channel<'a>], key: &str) -> Option<Option<&'a Value>> {
    let mut values = channels.iter().filter_map(|c| c.def.get(key));
    let first = values.next();
    values.all(|v| Some(v) == first).then_some(first)
}

impl<'a> Scale<'a> {
    pub(super) fn build(layers: &[Layer<'a>], i: usize) -> Option<Self> {
        let channels: Vec<_> = layers.iter().filter_map(|l| l.channels[i]).collect();
        let first = *channels.first()?;
        let kind = first.kind;
        let unit = first.unit.unwrap_or_default();
        if channels
            .iter()
            .any(|c| c.kind != kind || c.unit.unwrap_or_default() != unit)
        {
            return None;
        }
        let scale = shared(&channels, "scale")?;
        if let Some(s) = scale {
            for key in s.as_object()?.keys().map(String::as_str) {
                match key {
                    "type" | "domain" | "reverse" => (),
                    "range" if i == COLOR && kind == Kind::Category => (),
                    "zero" | "clamp" if kind != Kind::Category => (),
                    "nice" if s[key] == false => (),
                    "exponent" if s["type"] == "pow" => (),
                    _ => return None,
                }
            }
        }
        let s = scale.unwrap_or(&Value::Null);
        let domain = if kind == Kind::Category {
            match (i, s.get("type").map(Value::as_str)) {
                (_, None)
                | (COLOR, Some(Some("ordinal")))
                | (X | Y, Some(Some("band" | "point"))) => (),
                _ => return None,
            }
            if s["type"] == "point" && layers.iter().any(|l| l.mark == Mark::Bar) {
                return None;
            }
            Domain::Categories(categories(layers, i, s, shared(&channels, "sort")?)?)
        } else {
            continuous(layers, i, s, kind)?
        };
        let mut palette = Vec::new();
        if i == COLOR
            && let Domain::Categories(items) = &domain
        {
            if let Some(range) = s.get("range") {
                for entry in range.as_array()? {
                    palette.push(color(entry)?);
                }
            } else {
                palette.extend_from_slice(PALETTE);
            }
            if items.len() > palette.len() {
                return None;
            }
            if flag(s, "reverse", false)? {
                palette[..items.len()].reverse();
            }
        }
        let guide = shared(&channels, if i == COLOR { "legend" } else { "axis" })?;
        let hidden = guide.is_some_and(Value::is_null);
        let mut result = Self {
            domain,
            reverse: flag(s, "reverse", false)? ^ (i == Y && kind != Kind::Category),
            palette,
            ticks: Vec::new(),
            title: String::new(),
            angle: None,
            grid: false,
            hidden,
        };
        if !hidden {
            for c in &channels {
                let title = c.title(guide)?;
                if !title.is_empty() && !result.title.split(", ").any(|t| t == title) {
                    if !result.title.is_empty() {
                        result.title.push_str(", ");
                    }
                    result.title.push_str(&title);
                }
            }
            result.guides(i, guide, kind, unit)?;
        }
        Some(result)
    }

    fn guides(
        &mut self,
        i: usize,
        guide: Option<&Value>,
        kind: Kind,
        unit: Unit<'_>,
    ) -> Option<()> {
        if let Some(g) = guide {
            if i == COLOR {
                keys(g, &["title", "format", "tickCount"])?;
            } else {
                keys(
                    g,
                    &[
                        "title",
                        "format",
                        "labels",
                        "grid",
                        "labelAngle",
                        "tickCount",
                    ],
                )?;
            }
        }
        let g = guide.unwrap_or(&Value::Null);
        let labels = flag(g, "labels", true)?;
        self.grid = flag(g, "grid", kind != Kind::Category && i != COLOR)?;
        if i == X && g.get("labelAngle").is_some() {
            self.angle = Some(number(g, "labelAngle", 0., -90., 0.)?);
        } else if g.get("labelAngle").is_some() {
            return None;
        }
        let mut format = match g.get("format") {
            Some(value) if value.as_str()?.len() <= 64 => Some(value.as_str()?),
            Some(_) => return None,
            None => None,
        };
        let mut tick = |position: f64, value: Cell<'_>, format: Option<&str>| -> Option<()> {
            let label = if labels {
                value.label(kind, unit, format)?
            } else {
                String::new()
            };
            self.ticks.push((position, label));
            Some(())
        };
        match &self.domain {
            Domain::Categories(keys) => {
                for (j, &key) in keys.iter().enumerate() {
                    let pos = (j as f64 + 0.5) / keys.len() as f64;
                    tick(
                        if self.reverse && i != COLOR {
                            1. - pos
                        } else {
                            pos
                        },
                        key,
                        format,
                    )?;
                }
            }
            Domain::Continuous {
                transform,
                min,
                max,
                ..
            } => {
                // A small integer domain (in particular count) needs integer ticks.
                let span = (max - min).abs();
                let default_count = if matches!(transform, Transform::Linear)
                    && min.fract() == 0.
                    && max.fract() == 0.
                    && (1.0..5.0).contains(&span)
                {
                    span as u64 + 1
                } else {
                    6
                };
                let count = g
                    .get("tickCount")
                    .map_or(Some(default_count), Value::as_u64)?;
                if !(2..=32).contains(&count) {
                    return None;
                }
                if kind == Kind::Time && format.is_none() {
                    if span > 0. && span < 60_000. {
                        format = Some("%H:%M:%S");
                    } else if span > 0. && span < 86_400_000. * count as f64 {
                        format = Some("%m-%d %H:%M");
                    }
                }
                let count = if min == max { 1 } else { count };
                for j in 0..count {
                    let pos = if count == 1 {
                        0.5
                    } else {
                        j as f64 / (count - 1) as f64
                    };
                    let v = transform.inverse((1. - pos) * min + pos * max);
                    if !v.is_finite() {
                        return None;
                    }
                    tick(
                        if self.reverse { 1. - pos } else { pos },
                        Cell::Number(v),
                        format,
                    )?;
                }
            }
        }
        Some(())
    }

    pub(super) fn pos(&self, key: Cell<'_>) -> Option<f64> {
        let t = match &self.domain {
            Domain::Categories(keys) => {
                let j = keys.iter().position(|k| *k == key)?;
                (j as f64 + 0.5) / keys.len() as f64
            }
            Domain::Continuous {
                transform,
                min,
                max,
                clamp,
            } => {
                let t = fraction(transform.forward(key.number()?)?, *min, *max);
                if !clamp && !(0.0..=1.0).contains(&t) {
                    return None;
                }
                t.clamp(0., 1.)
            }
        };
        Some(if self.reverse { 1. - t } else { t })
    }

    pub(super) fn baseline(&self) -> Option<f64> {
        let Domain::Continuous {
            transform,
            min,
            max,
            ..
        } = self.domain
        else {
            return None;
        };
        let zero = transform.forward(0.).unwrap_or(f64::NEG_INFINITY);
        let t = if min == max {
            0.5
        } else {
            fraction(zero, min, max).clamp(0., 1.)
        };
        Some(if self.reverse { 1. - t } else { t })
    }

    pub(super) fn bandwidth(&self, length: f64) -> f64 {
        match &self.domain {
            Domain::Categories(items) => length / items.len() as f64 * 0.88,
            Domain::Continuous { .. } => 5.,
        }
    }

    pub(super) fn paint(&self, value: Cell<'_>) -> Option<(&'a str, f64)> {
        match &self.domain {
            Domain::Categories(items) => {
                Some((self.palette[items.iter().position(|k| *k == value)?], 1.))
            }
            Domain::Continuous { .. } => Some((PALETTE[0], 0.18 + 0.82 * self.pos(value)?)),
        }
    }

    pub(super) fn swatch(&self, j: usize) -> (&str, f64) {
        match &self.domain {
            Domain::Categories(_) => (self.palette[j], 1.),
            Domain::Continuous { .. } => (PALETTE[0], 0.18 + 0.82 * self.ticks[j].0),
        }
    }
}
