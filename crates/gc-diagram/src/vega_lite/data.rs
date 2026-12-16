use std::collections::BTreeMap;

use super::value::Unit;
use super::{CHANNELS, COLOR, Cell, DETAIL, Kind, Layer, Mark, ORDER, TEXT, THETA, Value, X, Y};

#[derive(Clone, Copy)]
enum Aggregate {
    Count,
    Sum,
    Mean,
    Min,
    Max,
}

#[derive(Clone, Copy)]
pub(super) struct Channel<'a> {
    pub def: &'a Value,
    pub kind: Kind,
    pub unit: Option<Unit<'a>>,
    field: &'a str,
    op: Option<Aggregate>,
}

impl<'a> Channel<'a> {
    pub(super) fn parse(def: &'a Value, i: usize, sample: &Value) -> Option<Self> {
        for key in def.as_object()?.keys().map(String::as_str) {
            match key {
                "field" | "type" | "title" | "aggregate" => (),
                "scale" if matches!(i, X | Y | COLOR) => (),
                "axis" if matches!(i, X | Y) => (),
                "legend" if i == COLOR => (),
                "stack" if matches!(i, X | Y | THETA) => (),
                "sort" if matches!(i, X | Y | COLOR | ORDER) => (),
                "format" if i == TEXT && def[key].as_str()?.len() <= 64 => (),
                _ => return None,
            }
        }
        let op = match def.get("aggregate") {
            None => None,
            Some(s) => Some(match s.as_str()? {
                "count" => Aggregate::Count,
                "mean" | "average" => Aggregate::Mean,
                "sum" => Aggregate::Sum,
                "min" => Aggregate::Min,
                "max" => Aggregate::Max,
                _ => return None,
            }),
        };
        let field = if matches!(op, Some(Aggregate::Count)) {
            ""
        } else {
            def.get("field")?.as_str()?
        };
        if field.len() > 512 || field.contains(['.', '[', ']', '\\']) {
            return None;
        }
        let kind = match def.get("type") {
            Some(t) => match t.as_str()? {
                "quantitative" => Kind::Quantity,
                "temporal" => Kind::Time,
                "nominal" | "ordinal" => Kind::Category,
                _ => return None,
            },
            None if op.is_some() || sample.get(field).is_some_and(Value::is_number) => {
                Kind::Quantity
            }
            None => Kind::Category,
        };
        if op.is_some() && kind != Kind::Quantity
            || kind != Kind::Category && i != ORDER && def.get("sort").is_some()
            || i == ORDER
                && def
                    .get("sort")
                    .is_some_and(|s| !matches!(s.as_str(), Some("ascending" | "descending")))
        {
            return None;
        }
        Some(Self {
            def,
            kind,
            field,
            op,
            unit: None,
        })
    }

    pub(super) fn title(self, guide: Option<&Value>) -> Option<String> {
        if let Some(title) = guide
            .and_then(|g| g.get("title"))
            .or_else(|| self.def.get("title"))
        {
            return if title.is_null() {
                Some(String::new())
            } else {
                Some(title.as_str()?.to_owned())
            };
        }
        let operation = match self.op {
            None => return Some(self.field.to_owned()),
            Some(Aggregate::Count) => return Some("Count of Records".to_owned()),
            Some(Aggregate::Min) => "Min",
            Some(Aggregate::Max) => "Max",
            Some(Aggregate::Sum) => "Sum",
            Some(Aggregate::Mean) => "Mean",
        };
        Some(format!("{operation} of {}", self.field))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Row<'a> {
    pub cells: [Cell<'a>; CHANNELS.len()],
    // Lower edge of a stacked bar/area. The upper edge replaces the measure in `cells`.
    pub base: Option<f64>,
}

impl<'a> Row<'a> {
    pub(super) fn series(&self) -> [Cell<'a>; 2] {
        [self.cells[COLOR], self.cells[DETAIL]]
    }
}

pub(super) fn rows<'a>(
    input: &'a [Value],
    channels: &mut [Option<Channel<'a>>; CHANNELS.len()],
) -> Option<Vec<Row<'a>>> {
    let aggregate = channels.iter().flatten().any(|c| c.op.is_some());
    let mut groups = BTreeMap::new();
    let mut output: Vec<Row<'a>> = Vec::with_capacity(if aggregate { 0 } else { input.len() });
    for value in input {
        let mut cells = [Cell::Empty; CHANNELS.len()];
        let mut key = cells;
        for (i, channel) in channels.iter_mut().enumerate() {
            let Some(c) = channel else { continue };
            cells[i] = if matches!(c.op, Some(Aggregate::Count)) {
                Cell::Number(1.)
            } else {
                Cell::read(value.get(c.field)?, c.kind, &mut c.unit)?
            };
            if c.op.is_none() {
                key[i] = cells[i];
            }
        }
        if aggregate {
            // A group's first occurrence fixes its position, even for `sort: null`.
            let (index, count) = groups.entry(key).or_insert((output.len(), 0usize));
            *count += 1;
            if *count > 1 {
                let stored = &mut output[*index].cells;
                for (i, channel) in channels.iter().enumerate() {
                    let Some(op) = channel.and_then(|c| c.op) else {
                        continue;
                    };
                    let (a, b) = (stored[i].number()?, cells[i].number()?);
                    let n = match op {
                        Aggregate::Min => a.min(b),
                        Aggregate::Max => a.max(b),
                        Aggregate::Sum | Aggregate::Count => a + b,
                        Aggregate::Mean => {
                            let k = *count as f64;
                            if a.signum() == b.signum() {
                                a + (b - a) / k
                            } else {
                                a - a / k + b / k
                            }
                        }
                    };
                    if !n.is_finite() {
                        return None;
                    }
                    stored[i] = Cell::Number(n);
                }
                continue;
            }
        }
        output.push(Row { cells, base: None });
    }
    Some(output)
}

impl Layer<'_> {
    pub(super) fn stack(&mut self) -> Option<()> {
        if !matches!(self.mark, Mark::Bar | Mark::Area | Mark::Arc) {
            return Some(());
        }
        let m = self.measure;
        let has_series = self.channels[DETAIL].is_some()
            || self.channels[COLOR].is_some_and(|c| c.kind == Kind::Category);
        let normalize = match self.channels[m]?.def.get("stack") {
            None if !has_series && m != THETA => return Some(()),
            Some(Value::Null) if m != THETA => return Some(()),
            None => false,
            Some(s) => match s.as_str()? {
                "zero" => false,
                "normalize" => true,
                _ => return None,
            },
        };
        if m != THETA && self.channels[ORDER].is_some() {
            return None;
        }
        if m == THETA {
            // Angles are normalized at draw time, including a single 360° slice.
            return Some(());
        }
        // Sort references, not the rows: `sort: null` on an axis or colour channel
        // must keep its original encounter order regardless of stacking order.
        let mut ordered: Vec<_> = self.rows.iter_mut().collect();
        ordered.sort_by(|a, b| {
            let cmp = a.series().cmp(&b.series());
            if m == X { cmp } else { cmp.reverse() }
        });
        let dimension = if m == X { Y } else { X };
        let mut sums = BTreeMap::new();
        for row in ordered {
            let value = row.cells[m].number()?;
            if normalize && value < 0. {
                return None;
            }
            let sum = sums
                .entry((row.cells[dimension], value < 0.))
                .or_insert(0_f64);
            row.base = Some(*sum);
            *sum += value;
            if !sum.is_finite() {
                return None;
            }
            row.cells[m] = Cell::Number(*sum);
        }
        if normalize {
            for row in &mut self.rows {
                let total = sums[&(row.cells[dimension], false)];
                if total == 0. {
                    return None;
                }
                row.base = Some(row.base? / total);
                row.cells[m] = Cell::Number(row.cells[m].number()? / total);
            }
            self.channels[m].as_mut()?.unit = None;
        }
        Some(())
    }
}
