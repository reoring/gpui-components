//! Inline Bases deliberately render a compact table, including for cards/list queries.
//! Only the evaluated, bounded snapshot crosses into the raster worker.

use std::fmt::Write as _;

use serde::Deserialize;

use super::{MERMAID_FONTS, escape};

// Read only the visible columns of an evaluated snapshot. Note identities and
// query evaluation stay with the host.
#[derive(Deserialize)]
struct Table {
    name: String,
    columns: Vec<Column>,
    rows: Vec<Row>,
    summaries: Vec<String>,
    total: usize,
    column_count: usize,
    warning: Option<String>,
}

#[derive(Deserialize)]
struct Column {
    key: String,
    label: String,
}

#[derive(Deserialize)]
struct Row {
    cells: Vec<String>,
    group: Option<String>,
}

const ROW: usize = 30;
const TITLE: usize = 40;

pub(super) fn svg(source: &str) -> Option<String> {
    if source.len() > 256 * 1024 {
        return None;
    }
    let table: Table = serde_json::from_str(source).ok()?;
    let cols = table.columns.len();
    if !(1..=6).contains(&cols)
        || table.rows.len() > 24
        || table.rows.iter().any(|row| row.cells.len() != cols)
        || !table.summaries.is_empty() && table.summaries.len() != cols
    {
        return None;
    }
    let width = (cols * 164).max(420);
    let col = width / cols;
    let mut body = String::new();
    let mut y = TITLE;
    let band = |out: &mut String, y| {
        write!(
            out,
            r#"<rect x="1" y="{y}" width="{}" height="{ROW}" fill="var(--surface)"/>"#,
            width - 2
        )
        .unwrap();
    };
    label(&mut body, 12, 25, width - 140, &table.name, "accent");
    label(
        &mut body,
        width - 115,
        25,
        110,
        &format!("{} notes", table.total),
        "muted",
    );
    band(&mut body, y);
    for (i, header) in table.columns.iter().enumerate() {
        label(
            &mut body,
            12 + i * col,
            y + 20,
            col - 20,
            &header.label,
            "muted",
        );
    }
    y += ROW;
    let mut group = None;
    for row in &table.rows {
        if group != row.group.as_ref() {
            group = row.group.as_ref();
            if let Some(title) = group {
                band(&mut body, y);
                label(&mut body, 12, y + 20, width - 24, title, "accent");
                y += ROW;
            }
        }
        for (i, value) in row.cells.iter().enumerate() {
            let tone = if matches!(
                table.columns[i].key.as_str(),
                "file.name" | "file.basename" | "file.path"
            ) {
                "accent"
            } else {
                "fg"
            };
            label(&mut body, 12 + i * col, y + 20, col - 20, value, tone);
        }
        y += ROW;
        write!(
            body,
            r#"<path d="M1 {y}H{}" stroke="var(--border)"/>"#,
            width - 1
        )
        .ok()?;
    }
    if table.rows.is_empty() {
        label(
            &mut body,
            12,
            y + 20,
            width - 24,
            "No matching notes",
            "muted",
        );
        y += ROW;
    }
    if !table.summaries.is_empty() {
        band(&mut body, y);
        for (i, text) in table.summaries.iter().enumerate() {
            label(&mut body, 12 + i * col, y + 20, col - 20, text, "fg");
        }
        y += ROW;
    }
    if table.total > table.rows.len() || table.column_count > cols {
        label(
            &mut body,
            12,
            y + 20,
            width - 24,
            &format!(
                "Showing {} of {} notes · {cols} of {} properties",
                table.rows.len(),
                table.total,
                table.column_count
            ),
            "muted",
        );
        y += ROW;
    }
    if let Some(warning) = &table.warning {
        label(&mut body, 12, y + 20, width - 24, warning, "warning");
        y += ROW;
    }
    let height = y + 2;
    Some(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="{MERMAID_FONTS}" font-size="13"><rect x="0.5" y="0.5" width="{}" height="{}" rx="6" fill="none" stroke="var(--border)"/>{body}</svg>"#,
        width - 1,
        height - 1
    ))
}

fn label(out: &mut String, x: usize, y: usize, width: usize, value: &str, tone: &str) {
    let mut text = String::new();
    let mut left = width.saturating_sub(14);
    for c in value.chars() {
        let advance = if c.is_ascii() { 8 } else { 14 };
        if left < advance {
            text.push('…');
            break;
        }
        text.push(if c.is_control() { ' ' } else { c });
        left -= advance;
    }
    write!(
        out,
        r#"<text x="{x}" y="{y}" fill="var(--{tone})">{}</text>"#,
        escape(&text)
    )
    .unwrap();
}
