//! Display math. STIX Two supplies both OpenType MATH metrics and glyph outlines, so a
//! machine without TeX or any installed math fonts gets the same layout.

mod paint;
mod parse;

use std::sync::LazyLock;

use latex_rust::{MathFont, MathStyle, layout_with_max_depth};

const MAX_DEPTH: usize = 20;
static FONT: LazyLock<Option<MathFont>> = LazyLock::new(|| MathFont::stix_two_math().ok());

pub(super) fn svg(source: &str) -> Option<String> {
    let formula = parse::formula(source)?;
    let font = FONT.as_ref()?;
    let layout = layout_with_max_depth(&formula, font, MathStyle::Display, MAX_DEPTH).ok()?;
    paint::svg(&layout, font)
}

#[cfg(test)]
mod tests {
    use super::*;
    use roxmltree::Document;

    fn dimensions(source: &str) -> (f32, f32) {
        let output = svg(source).unwrap();
        let doc = Document::parse(&output).unwrap();
        let root = doc.root_element();
        assert_eq!(root.attribute("fill"), Some("currentColor"));
        assert!(root.has_attribute("viewBox"));
        assert!(doc.descendants().any(|n| n.has_tag_name("path")));
        super::super::natural_size(root).unwrap()
    }

    #[test]
    fn rules_and_limits_use_display_metrics() {
        let (_, plain) = dimensions("x");
        let (_, scripted) = dimensions("x_i^2");
        assert!(scripted > plain);
        let (_, fraction) = dimensions(r"\frac{x}{x}");
        assert!(fraction > scripted);
        let output = svg(r"\frac{\sqrt[3]{x_i^2+\alpha}}{\beta}").unwrap();
        let doc = Document::parse(&output).unwrap();
        let rules = doc.descendants().filter(|n| n.has_tag_name("rect"));
        assert_eq!(rules.count(), 2); // fraction bar and radical vinculum
        assert!(dimensions(r"\sum_{k=0}^{n} k").1 > dimensions(r"\sum k").1);
        assert!(dimensions(r"\int_0^\infty e^{-x^2}\,dx").1 > plain);
    }

    #[test]
    fn matrices_stack_rows_and_grow_for_wide_cells() {
        let (width, height) = dimensions(r"\begin{bmatrix}a & b \\ c & d\end{bmatrix}");
        assert!(height > dimensions(r"\begin{bmatrix}a & b\end{bmatrix}").1);
        assert!(width < dimensions(r"\begin{bmatrix}a & b \\ c & d_{123}\end{bmatrix}").0);
    }

    #[test]
    fn japanese_text_tracks_the_surrounding_math_style() {
        let output = svg(r"\text{距離}=x_{\text{終}}-x_{\text{始}}").unwrap();
        let doc = Document::parse(&output).unwrap();
        let mut labels = doc.descendants().filter(|n| n.has_tag_name("text"));
        let size =
            |n: roxmltree::Node<'_, '_>| n.attribute("font-size").unwrap().parse::<f32>().unwrap();
        let first = labels.next().unwrap();
        let last = labels.next_back().unwrap();
        assert!(first.text().unwrap().starts_with('距'));
        assert_eq!(last.text(), Some("始"));
        assert!(size(first) > size(last));
    }

    #[test]
    fn invalid_or_expensive_input_stays_source() {
        for source in [
            "",
            "  ",
            r"\frac{1}",
            r"\input{file}",
            r"\unknown",
            r"\phantom{x}",
        ] {
            assert!(svg(source).is_none(), "{source}");
        }
        let nested = format!("{}x{}", "{".repeat(48), "}".repeat(48));
        let sparse = format!(
            r"\begin{{array}}{{{}}}{}x\end{{array}}",
            "c".repeat(100),
            r"x\\".repeat(100)
        );
        let aligned = format!(
            "{}x{}",
            r"\begin{aligned}a&".repeat(9),
            r"\end{aligned}".repeat(9)
        );
        for source in [
            nested,
            sparse,
            aligned,
            "x".repeat(4097),
            "'".repeat(500),
            r"\not".repeat(200),
        ] {
            assert!(svg(&source).is_none());
        }
    }
}
