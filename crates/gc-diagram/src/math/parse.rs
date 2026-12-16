use latex_rust::{
    Color, Dim, EnvRow, MathNode, MatrixStyle, ParseOptions, SpaceKind, parse_with_options,
};

use super::MAX_DEPTH;

const MAX_BYTES: usize = 4096;
const MAX_LAYOUT_WORK: usize = 2048;

pub(super) fn formula(source: &str) -> Option<MathNode> {
    if source.len() > MAX_BYTES || source.trim().is_empty() {
        return None;
    }
    // In latex-rust 2.x primes build a nested row, and prefix modifiers recurse without
    // entering a group. Limit those *before* parsing, independently of the parser's depth.
    let mut prefixes = source.matches('\'').count();
    let mut groups = 0_usize;
    for (i, tail) in source.split('\\').enumerate() {
        let command = tail.split(|c: char| !c.is_ascii_alphabetic()).next()?;
        // The 2.x infix rewrite inside braces matches prefixes as well as `\over`
        // itself. Don't turn a grouped accent like `{\overline{x}}` into a fraction.
        if groups > 0 && command.starts_with("over") && command != "over" {
            return None;
        }
        for byte in tail.bytes() {
            match byte {
                b'{' => groups += 1,
                b'}' => groups = groups.saturating_sub(1),
                _ => {}
            }
        }
        if i == 0 {
            continue;
        }
        match command {
            "not" | "displaystyle" | "textstyle" | "scriptstyle" | "scriptscriptstyle"
            | "limits" | "nolimits" => prefixes += 1,
            // Only the page's foreground is used. In particular don't invoke the TeX
            // colour model's arbitrary decimal exponent parser on untrusted input.
            "color" | "definecolor" | "colorbox" | "fcolorbox" | "textcolor" => return None,
            // A rule is parsed as a strut by this backend, not visible ink.
            "rule" => return None,
            _ => {}
        }
    }
    if prefixes > MAX_DEPTH {
        return None;
    }
    let options = ParseOptions::new().with_max_depth(MAX_DEPTH);
    let (mut node, _) = parse_with_options(source, &options).ok()?;
    let mut remaining = MAX_LAYOUT_WORK;
    prepare(&mut node, 1, &mut remaining)?;
    Some(node)
}

/// Charge for actual layout work, not just input bytes: sparse matrices are padded to
/// rectangles; alignment and stretchy annotations measure some children multiple times.
fn prepare(node: &mut MathNode, repeats: usize, remaining: &mut usize) -> Option<()> {
    use MathNode::*;
    *remaining = remaining.checked_sub(repeats)?;
    match node {
        Row(nodes) | Substack(nodes) => {
            for child in nodes {
                prepare(child, repeats, remaining)?;
            }
        }
        Matrix(style, spec, rows) => {
            let mut columns = 0;
            for row in &mut *rows {
                match row {
                    EnvRow::Hline => {}
                    EnvRow::Intertext(n) => prepare(n, repeats, remaining)?,
                    EnvRow::Cells { cells, number, .. } => {
                        columns = columns.max(cells.len());
                        for (column, cell) in cells.iter_mut().enumerate() {
                            let remeasure = *style == MatrixStyle::Aligned && column % 2 == 1;
                            prepare(
                                cell,
                                if remeasure { 3 * repeats } else { repeats },
                                remaining,
                            )?;
                        }
                        if let latex_rust::EqNumber::Tag { body, .. } = number {
                            prepare(body, repeats, remaining)?;
                        }
                    }
                }
            }
            let slots = rows.len().checked_mul(columns + spec.len())?;
            *remaining = remaining.checked_sub(slots.checked_mul(repeats)?)?;
        }
        Fraction(a, b) | Subscript(a, b) | Superscript(a, b) | CancelTo(a, b) => {
            prepare(a, repeats, remaining)?;
            prepare(b, repeats, remaining)?;
        }
        SubSup(a, b, c) => {
            for child in [a, b, c] {
                prepare(child, repeats, remaining)?;
            }
        }
        Radical(index, body) => {
            if let Some(index) = index {
                prepare(index, repeats, remaining)?;
            }
            prepare(body, repeats, remaining)?;
        }
        Delimited(_, body, _)
        | Accent(body, _)
        | Tag { body, .. }
        | Intertext(body)
        | Phantom(_, body)
        | Limit(Some(body)) => prepare(body, repeats, remaining)?,
        Sum(lo, hi) | Integral(_, lo, hi) | Product(lo, hi) => {
            for child in lo.iter_mut().chain(hi) {
                prepare(child, repeats, remaining)?;
            }
        }
        OverUnder(base, over, under) => {
            prepare(base, repeats, remaining)?;
            for child in over.iter_mut().chain(under) {
                prepare(child, 2 * repeats, remaining)?;
            }
        }
        Atom(ch, _) if full_width(*ch) => *node = ideograph(*ch),
        Text(text, style) => {
            *remaining = remaining.checked_sub(text.chars().count() * repeats)?;
            if text.contains(full_width) {
                let mut parts = Vec::new();
                let mut start = 0;
                for (i, ch) in text.match_indices(full_width) {
                    if start < i {
                        parts.push(Text(text[start..i].to_owned(), *style));
                    }
                    parts.push(ideograph(ch.chars().next()?));
                    start = i + ch.len();
                }
                if start < text.len() {
                    parts.push(Text(text[start..].to_owned(), *style));
                }
                *node = Row(parts);
            }
        }
        Operator(name, _) => *remaining = remaining.checked_sub(name.len() * repeats)?,
        Space(SpaceKind::Hspace(d)) if d.is_nan() || d.abs() > Dim::from_i64(64) => return None,
        // References can expand a tag at every use. There is no document-wide label
        // context in this renderer. Colour wrappers are reserved for the fallback below.
        Ref(_) | Color(..) | TextColor(..) | ColorBox(..) | FColorBox(..) => return None,
        Atom(..) | Space(_) | Symbol(_) | Limit(None) | SizedDelim(..) | Label(_) | Hline
        | NoNumber | Strut(..) => {}
    }
    Some(())
}

fn full_width(ch: char) -> bool {
    matches!(ch, '\u{2e80}'..='\u{a4cf}' | '\u{ac00}'..='\u{d7a3}' | '\u{f900}'..='\u{faff}'
        | '\u{ff01}'..='\u{ff60}' | '\u{20000}'..='\u{323af}')
}

/// STIX has no CJK face. Reserve a full em in the active TeX style; use the otherwise
/// unused 24-bit foreground tag to carry the scalar through layout, including scripts,
/// reordered limits and phantoms. The SVG painter supplies the platform's Japanese font.
fn ideograph(ch: char) -> MathNode {
    let [_, r, g, b] = u32::from(ch).to_be_bytes();
    MathNode::Color(
        Color::rgb(r, g, b),
        Box::new(MathNode::Row(vec![
            MathNode::Strut(Dim::ratio(88, 100), Dim::ratio(12, 100)),
            MathNode::Space(SpaceKind::Quad),
        ])),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preflight_does_not_let_an_accent_become_a_fraction() {
        assert!(matches!(
            formula(r"{x \over y}"),
            Some(MathNode::Fraction(..))
        ));
        assert!(matches!(
            formula(r"\overline{x}"),
            Some(MathNode::Accent(..))
        ));
        assert!(formula(r"\frac{\overline{x}}{y}").is_none());
    }

    #[test]
    fn user_colours_cannot_inject_fallback_characters() {
        assert!(formula(r"\textcolor[HTML]{00003C}{x}").is_none());
        assert!(formula(r"\definecolor{a}{gray}{0e2000000000}\color{a} x").is_none());
    }
}
