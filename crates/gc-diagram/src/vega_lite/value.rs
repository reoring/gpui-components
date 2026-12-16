//! Cell coercion and the small, declarative subset of d3-format used by axes and text.

use std::cmp::Ordering;
use std::fmt::Write;

use serde_json::Value;
use time::{
    Date, OffsetDateTime, format_description::well_known::Rfc3339, macros::format_description,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Category,
    Quantity,
    Time,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Cell<'a> {
    Empty,
    Number(f64),
    Label(&'a str),
    Flag(bool),
}

// Every number is finite. Numeric categories sort numerically, never by their printed form.
impl Eq for Cell<'_> {}

impl PartialOrd for Cell<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Cell<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        use Cell::*;
        match (self, other) {
            (Number(a), Number(b)) => a.partial_cmp(b).expect("finite cells"),
            (Label(a), Label(b)) => a.cmp(b),
            (Flag(a), Flag(b)) => a.cmp(b),
            (Empty, Empty) => Ordering::Equal,
            (Empty, _) | (Number(_), Label(_) | Flag(_)) | (Label(_), Flag(_)) => Ordering::Less,
            _ => Ordering::Greater,
        }
    }
}

impl<'a> Cell<'a> {
    pub(super) fn number(self) -> Option<f64> {
        if let Self::Number(n) = self {
            Some(n)
        } else {
            None
        }
    }

    pub(super) fn read(value: &'a Value, kind: Kind, unit: &mut Option<Unit<'a>>) -> Option<Self> {
        match kind {
            Kind::Category => match value {
                Value::Number(n) => Some(Self::Number(n.as_f64()?)),
                Value::String(s) => Some(Self::Label(s)),
                Value::Bool(b) => Some(Self::Flag(*b)),
                _ => None,
            },
            Kind::Time => Some(Self::Number(timestamp(value)?)),
            Kind::Quantity => {
                let (n, found) = match value {
                    Value::String(s) => quantity(s)?,
                    _ => (value.as_f64()?, Unit::default()),
                };
                if unit.is_some_and(|existing| existing != found) || !n.is_finite() {
                    return None;
                }
                *unit = Some(found);
                Some(Self::Number(n))
            }
        }
    }

    pub(super) fn label(self, kind: Kind, unit: Unit<'_>, format: Option<&str>) -> Option<String> {
        match self {
            Self::Number(n) if kind == Kind::Time => date_label(n, format),
            Self::Number(n) => numeric_label(n, unit, format),
            Self::Label(s) if format.is_none() && s.len() <= 512 => Some(s.to_owned()),
            Self::Flag(b) if format.is_none() => Some(b.to_string()),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) struct Unit<'a> {
    prefix: &'a str,
    suffix: &'a str,
}

fn quantity(s: &str) -> Option<(f64, Unit<'_>)> {
    let s = s.trim();
    if let Ok(n) = s.parse::<f64>() {
        return Some((n, Unit::default()));
    }
    let first = s.chars().next()?;
    let (prefix, rest) = if matches!(first, '$' | '¥' | '€' | '£' | '￥') {
        s.split_at(first.len_utf8())
    } else {
        ("", s)
    };
    let end = rest.rfind(|c: char| c.is_ascii_digit())? + 1;
    let (digits, suffix) = rest.split_at(end);
    let symbol = suffix.trim();
    if suffix.len() > 32
        || !prefix.is_empty() && !suffix.is_empty()
        || !(matches!(symbol, "" | "%" | "‰")
            || symbol
                .chars()
                .all(|c| c.is_alphabetic() || matches!(c, '°' | '/' | '²' | '³')))
    {
        return None;
    }
    let digits = digits.trim_start();
    let mut n = if digits.contains(',') {
        let integer = digits.trim_start_matches(['+', '-']).split('.').next()?;
        let mut groups = integer.split(',');
        let head = groups.next()?;
        if !(1..=3).contains(&head.len())
            || !head.bytes().all(|b| b.is_ascii_digit())
            || groups.any(|part| part.len() != 3 || !part.bytes().all(|b| b.is_ascii_digit()))
            || digits
                .split_once('.')
                .is_some_and(|(_, frac)| frac.contains(','))
        {
            return None;
        }
        digits.replace(',', "").parse::<f64>().ok()?
    } else {
        digits.parse::<f64>().ok()?
    };
    if symbol == "%" {
        n /= 100.;
    }
    if symbol == "‰" {
        n /= 1000.;
    }
    Some((n, Unit { prefix, suffix }))
}

fn numeric_label(n: f64, mut unit: Unit<'_>, format: Option<&str>) -> Option<String> {
    let mut abs = n.abs();
    let mut grouped = false;
    let mut precision = None;
    let mut sign = "";
    if let Some(format) = format {
        let mut f = format;
        if let Some(rest) = f.strip_prefix('+') {
            sign = "+";
            f = rest;
        }
        if let Some(rest) = f.strip_prefix('$') {
            unit.prefix = "$";
            f = rest;
        }
        if let Some(rest) = f.strip_prefix(',') {
            grouped = true;
            f = rest;
        }
        if let Some(rest) = f.strip_suffix('%') {
            unit.suffix = "%";
            f = rest;
            precision = Some(6);
        } else if let Some(rest) = f.strip_suffix('f') {
            f = rest;
            precision = Some(6);
        } else if f == "d" {
            f = "";
            precision = Some(0);
        }
        if !f.is_empty() {
            precision?;
            let p = f.strip_prefix('.')?.parse::<usize>().ok()?;
            if p > 15 {
                return None;
            }
            precision = Some(p);
        }
    }
    match unit.suffix.trim() {
        "%" => abs *= 100.,
        "‰" => abs *= 1000.,
        _ => (),
    }
    if !abs.is_finite() {
        return None;
    }
    if n < 0. {
        sign = "-";
    }
    let mut digits = if let Some(p) = precision {
        format!("{abs:.p$}")
    } else if abs != 0. && !(1e-5..1e12).contains(&abs) {
        format!("{abs:.5e}")
    } else {
        let mut text = format!("{abs:.10}");
        text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
        text
    };
    if grouped && !digits.contains('e') {
        let mut left = digits.find('.').unwrap_or(digits.len());
        while left > 3 {
            left -= 3;
            digits.insert(left, ',');
        }
    }
    Some(format!("{sign}{}{digits}{}", unit.prefix, unit.suffix))
}

fn timestamp(value: &Value) -> Option<f64> {
    if let Some(ms) = value.as_i64() {
        OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).ok()?;
        return Some(ms as f64);
    }
    let text = value.as_str()?;
    let date = if let Ok(day) = Date::parse(text, format_description!("[year]-[month]-[day]")) {
        day.midnight().assume_utc()
    } else {
        OffsetDateTime::parse(text, &Rfc3339).ok()?
    };
    Some((date.unix_timestamp_nanos() / 1_000_000) as f64)
}

fn date_label(ms: f64, format: Option<&str>) -> Option<String> {
    let date = OffsetDateTime::from_unix_timestamp_nanos(ms.round() as i128 * 1_000_000).ok()?;
    let mut out = String::new();
    let mut chars = format.unwrap_or("%Y-%m-%d").chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next()? {
            'Y' => write!(out, "{:04}", date.year()).ok()?,
            'm' => write!(out, "{:02}", date.month() as u8).ok()?,
            'd' => write!(out, "{:02}", date.day()).ok()?,
            'H' => write!(out, "{:02}", date.hour()).ok()?,
            'M' => write!(out, "{:02}", date.minute()).ok()?,
            'S' => write!(out, "{:02}", date.second()).ok()?,
            '%' => out.push('%'),
            _ => return None,
        }
    }
    Some(out)
}
