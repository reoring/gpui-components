//! Offline D2. Drive the native backend one stage at a time: an input size limit alone
//! doesn't bound substitutions, grid allocation or the number of bends in the layout.

use std::borrow::Cow;
use std::fmt::Write as _;

use d2_render::native::{graph, layout, parser, render, theme::Theme};

use super::{MAX_NATURAL, MAX_SVG_BYTES, MERMAID_FONTS};

const MAX_NODES: usize = 128;
// Each edge spanning ranks adds a dummy vertex per intermediate rank. The backend
// scans all resulting segments for every vertex in each ordering sweep.
const MAX_EDGES: usize = 64;
const MAX_DEPTH: usize = 16;
const PAD: f64 = 20.0;
const SURFACE: &str = "var(--surface)";
const THEME: Theme = Theme {
    id: 0,
    name: "GPUI",
    n: [
        "currentColor",
        "currentColor",
        "var(--muted)",
        SURFACE,
        SURFACE,
        SURFACE,
        "var(--paper)",
    ],
    b: [
        "var(--accent)",
        "var(--muted)",
        SURFACE,
        SURFACE,
        SURFACE,
        SURFACE,
    ],
    aa: ["var(--accent)", SURFACE, SURFACE],
    ab: [SURFACE; 2],
    special: &[],
};

pub(super) fn svg(source: &str) -> Option<String> {
    let source = prepare(source)?;
    let mut map = parser::parse(&source).ok()?;
    let mut segments = 1024;
    let mut edges = MAX_EDGES;
    check_map(&mut map, 0, &mut segments, &mut edges)?;
    let mut graph = graph::compile(&map).ok()?;
    check_graph(&mut graph)?;
    let layout = layout::layout(&graph);
    let width = layout.bounds.w + 2.0 * PAD;
    let height = layout.bounds.h + 2.0 * PAD;
    if ![width, height].into_iter().all(valid_size) {
        return None;
    }
    let raw = render::render(
        &graph,
        &layout,
        &render::SvgOptions {
            theme: &THEME,
            pad: PAD,
            xml_tag: false,
            version: false,
            salt: String::new(),
        },
    );
    if raw.len() > MAX_SVG_BYTES {
        return None;
    }

    // The backend emits only a viewBox, and its font lists have no CJK faces. Its
    // XML writer escapes quotes in user text as well as in attribute values.
    let mut out = String::with_capacity(raw.len() + 64);
    write!(out, "<svg width=\"{width:.2}\" height=\"{height:.2}\" ").ok()?;
    let mut rest = raw.strip_prefix("<svg ")?;
    while let Some((before, after)) = rest.split_once(" font-family=\"") {
        let (family, tail) = after.split_once('"')?;
        out.push_str(before);
        out.push_str(" font-family=\"");
        if family.ends_with("monospace") {
            out.push_str("Menlo, Consolas, monospace, ");
        }
        out.push_str(MERMAID_FONTS);
        out.push('"');
        rest = tail;
    }
    out.push_str(rest);
    (out.len() <= MAX_SVG_BYTES).then_some(out)
}

/// D2 permits a bare hex paint after a colon; the native parser otherwise takes
/// that hash for a comment. Only quote literal hex values, never hashes in strings
/// or comments. Reject unterminated block comments (the parser accepts EOF).
fn prepare(source: &str) -> Option<Cow<'_, str>> {
    // The parser recursively descends maps before we can inspect the AST. Count
    // even quoted braces here, so malformed strings cannot defeat the stack bound.
    if source.len() > 256 * 1024
        || source.matches('{').count() > 128
        // Block strings are outside this renderer's subset. Avoid even entering
        // the native block scanner, whose cost depends on the delimiter length.
        || source.contains('|') && source.split(':').skip(1).any(|s| s.trim_start().starts_with('|'))
        || source.chars().any(|c| matches!(c, '\0'..='\x08' | '\x0b' | '\x0c' | '\x0e'..='\x1f' | '\u{fffe}' | '\u{ffff}'))
    {
        return None;
    }
    if !source.contains('#') && !source.contains("\"\"\"") {
        return Some(Cow::Borrowed(source));
    }
    let bytes = source.as_bytes();
    let mut out = String::new();
    let mut copied = 0;
    let mut i = 0;
    let mut start = true;
    let mut value = false;
    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\r' | b'\t' => {}
            b'\n' | b';' | b'{' | b'}' => {
                value = false;
                start = true;
            }
            b':' if !value => {
                start = true;
                value = true;
            }
            b'.' if !value => start = true,
            b'<' | b'-' if !value && bytes.get(i + 1) == Some(&b'-') => {
                i += if bytes[i] == b'<' && bytes.get(i + 2) == Some(&b'>') {
                    2
                } else {
                    1
                };
                start = true;
            }
            b'-' if !value && bytes.get(i + 1) == Some(&b'>') => {
                i += 1;
                start = true;
            }
            b'"' if start && !value && bytes[i..].starts_with(b"\"\"\"") => {
                i += source[i + 3..].find("\"\"\"")? + 6;
                continue;
            }
            q @ (b'"' | b'\'') if start => {
                i += 1;
                while *bytes.get(i)? != q {
                    if q == b'"' && bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
                start = false;
            }
            b'#' if start && value => {
                let end = i
                    + 1
                    + bytes[i + 1..]
                        .iter()
                        .take_while(|c| c.is_ascii_hexdigit())
                        .count();
                if !matches!(end - i, 4 | 5 | 7 | 9) {
                    return None;
                }
                out.push_str(&source[copied..i]);
                out.push('"');
                out.push_str(&source[i..end]);
                out.push('"');
                copied = end;
                i = end;
                start = false;
                continue;
            }
            b'#' => {
                // A trailing comment can touch a bare label without a space.
                if value && !bytes[i - 1].is_ascii_whitespace() {
                    out.push_str(&source[copied..i]);
                    out.push(' ');
                    copied = i;
                }
                i += source[i..].find('\n').unwrap_or(source.len() - i);
                continue;
            }
            _ => start = false,
        }
        i += 1;
    }
    if copied == 0 {
        Some(Cow::Borrowed(source))
    } else {
        out.push_str(&source[copied..]);
        Some(Cow::Owned(out))
    }
}

/// Check before compilation: dotted paths create implicit parents, a chain copies
/// its attributes per link, and scoped variables/classes can expand other maps.
fn check_map(
    map: &mut parser::Map,
    depth: usize,
    segments: &mut usize,
    edges: &mut usize,
) -> Option<()> {
    for stmt in &mut map.stmts {
        *edges = edges.checked_sub(stmt.ops.len())?;
        for key in &mut stmt.keys {
            *segments = segments.checked_sub(key.len())?;
            if depth + key.len() > MAX_DEPTH {
                return None;
            }
            for seg in key {
                if seg.text.is_empty() || seg.text.len() > 512 {
                    return None;
                }
                if seg.quoted {
                    continue;
                }
                let name = &mut seg.text;
                if name.starts_with(['@', '&', '|', '('])
                    || name.starts_with("!&")
                    || name.contains(['\\', '<', '>'])
                    || matches!(
                        name.as_str(),
                        "vars"
                            | "classes"
                            | "class"
                            | "annotation"
                            | "elk-layer-constraint"
                            | "ports"
                            | "icon"
                            | "link"
                            | "tooltip"
                    )
                {
                    return None;
                }
                if name.as_str() == "3D" {
                    name.make_ascii_lowercase();
                }
            }
        }
        // The compiler otherwise silently discards extra child segments/maps on
        // scalar properties (e.g. `a.shape.typo: circle`).
        let path = &stmt.keys[0];
        if let Some(i) = path.iter().position(|s| {
            !s.quoted
                && matches!(
                    s.text.as_str(),
                    "shape"
                        | "label"
                        | "direction"
                        | "near"
                        | "width"
                        | "height"
                        | "grid-rows"
                        | "grid-columns"
                        | "grid-gap"
                        | "vertical-gap"
                        | "horizontal-gap"
                )
        }) && (i + 1 != path.len() || stmt.map.is_some() || stmt.value.is_none())
        {
            return None;
        }
        if let Some(v) = &mut stmt.value {
            if v.block
                || v.items.is_some()
                || v.text.len() > 2048
                || (v.quote != Some('\'') && v.text.contains("${"))
                || (v.quote.is_none()
                    && (v.text.starts_with('@')
                        || v.text.contains('\\')
                        || matches!(v.text.as_str(), "null" | "suspend" | "unsuspend")))
            {
                return None;
            }
            if stmt.keys[0]
                .last()
                .is_some_and(|s| !s.quoted && s.text == "shape")
                && v.text == "stored-data"
            {
                v.text.replace_range(6..7, "_");
            }
        }
        if let Some(inner) = &mut stmt.map {
            check_map(inner, depth + stmt.keys[0].len(), segments, edges)?;
        }
    }
    Some(())
}

fn valid_size(n: f64) -> bool {
    (0.0..=f64::from(MAX_NATURAL)).contains(&n)
}

fn valid_style(style: &graph::Style) -> bool {
    [&style.fill, &style.stroke, &style.font_color]
        .into_iter()
        .flatten()
        .all(|paint| {
            paint.len() <= 64
                && (paint == "transparent" || paint.parse::<svgtypes::Color>().is_ok())
        })
        && matches!(style.font.as_deref(), None | Some("mono" | "default"))
        && matches!(style.text_transform.as_deref(), None | Some("none"))
        && style.border_radius.is_none_or(|r| r <= 20.0)
        && style.filled.is_none()
}

fn check_graph(g: &mut graph::Graph) -> Option<()> {
    if !g.warnings.is_empty() || !(2..=MAX_NODES + 1).contains(&g.objects.len()) {
        return None;
    }
    // The root is the board, not a drawable node. Only its background is drawn.
    let root = &mut g.objects[0];
    let fill = root.style.fill.take();
    if root.shape_set
        || root.width.is_some()
        || root.height.is_some()
        || root.style != graph::Style::default()
    {
        return None;
    }
    root.style.fill = fill;
    // A chain repeats its label on every edge and dotted IDs repeat their full
    // ancestry in SVG class names. Bound that expansion before building any XML.
    let mut remaining = MAX_SVG_BYTES / 2;
    let mut account = |s: &str| {
        // Each extra line becomes its own positioned tspan.
        remaining = remaining.checked_sub(s.len() + 64 * s.matches('\n').count())?;
        Some(())
    };
    for node in &mut g.objects {
        account(&node.abs)?;
        account(node.label_text())?;
        if node.level > MAX_DEPTH
            || matches!(node.shape.as_str(), "image" | "hierarchy")
            || !valid_style(&node.style)
            || [
                node.width,
                node.height,
                node.grid_gap,
                node.vertical_gap,
                node.horizontal_gap,
            ]
            .into_iter()
            .flatten()
            .any(|n| !valid_size(n))
            || [node.grid_rows, node.grid_columns]
                .into_iter()
                .flatten()
                .any(|n| n > MAX_NODES)
        {
            return None;
        }
        if matches!(node.shape.as_str(), "circle" | "square") {
            let side = node.width.into_iter().chain(node.height).reduce(f64::max);
            node.width = side;
            node.height = side;
        }
    }
    for edge in &g.edges {
        account(&edge.key)?;
        for text in [
            edge.label.as_deref(),
            edge.src_head.as_ref().and_then(|h| h.label.as_deref()),
            edge.dst_head.as_ref().and_then(|h| h.label.as_deref()),
        ]
        .into_iter()
        .flatten()
        {
            account(text)?;
        }
        let style = &edge.style;
        if !valid_style(style)
            || style.fill.is_some()
            || style.shadow.is_some()
            || style.multiple.is_some()
            || style.double_border.is_some()
            || style.three_d.is_some()
            || style.border_radius.is_some()
        {
            return None;
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use roxmltree::Document;

    #[test]
    fn draws_nested_japanese_nodes_and_styles_without_turning_labels_into_markup() {
        let source = r##"
            """ # comment
                hidden -> node """
            direction: right
            web: "利用者 <&> \"#fff\"" { shape: circle }
            services: 本番 {
                "api.v1": '受付 #1'
                db: 保管 { shape: cylinder; style.fill: #abc123 }
                "api.v1" -> db: 書き込み { style: { stroke: "#123456"; stroke-dash: 3 } }
                _.web <-> "api.v1": 通信 # comment
            }
            services.db -> web: "<script>危険</script>"
        "##;
        let xml = svg(source).unwrap();
        let doc = Document::parse(&xml).unwrap();
        let root = doc.root_element();
        for dim in ["width", "height"] {
            assert!(root.attribute(dim).unwrap().parse::<f64>().unwrap() > 0.0);
        }
        assert!(root.attribute("viewBox").is_some());
        let labels: Vec<_> = doc
            .descendants()
            .filter(|n| n.has_tag_name("tspan"))
            .filter_map(|n| n.text())
            .collect();
        assert_eq!(labels.len(), 7);
        for label in [
            "利用者 <&> \"#fff\"",
            "本番",
            "受付 #1",
            "保管",
            "書き込み",
            "通信",
            "<script>危険</script>",
        ] {
            assert!(labels.contains(&label), "{labels:?}");
        }
        assert!(!doc.descendants().any(|n| n.has_tag_name("script")));
        assert!(doc.descendants().any(|n| n.has_tag_name("ellipse")));
        assert!(
            doc.descendants()
                .any(|n| n.attribute("fill") == Some("#abc123"))
        );
        assert!(doc.descendants().any(
            |n| n.attribute("stroke") == Some("#123456") && n.has_attribute("stroke-dasharray")
        ));
        assert!(xml.contains(MERMAID_FONTS));
        assert!(xml.contains("var(--accent)"));
    }

    #[test]
    fn direction_controls_layout_not_just_arrowheads() {
        for (dir, axis, increasing) in [
            ("right", "x", true),
            ("left", "x", false),
            ("down", "y", true),
            ("up", "y", false),
        ] {
            let xml = svg(&format!("direction: {dir}; A -> B")).unwrap();
            let doc = Document::parse(&xml).unwrap();
            let pos = |label: &str| {
                doc.descendants()
                    .find(|n| n.has_tag_name("tspan") && n.text() == Some(label))
                    .unwrap()
                    .parent_element()
                    .unwrap()
                    .attribute(axis)
                    .unwrap()
                    .parse::<f64>()
                    .unwrap()
            };
            assert_ne!(pos("A"), pos("B"));
            assert_eq!(pos("A") < pos("B"), increasing, "{dir}");
        }
    }

    #[test]
    fn chains_parallel_edges_and_reverse_markers_keep_their_endpoints() {
        let xml = svg("A -> B -- C <- D: 流れ; a <-> b; A -> B").unwrap();
        let doc = Document::parse(&xml).unwrap();
        let markers = doc
            .descendants()
            .filter(|n| n.has_tag_name("path") && n.attribute("fill") == Some("none"))
            .map(|n| {
                (
                    n.has_attribute("marker-start"),
                    n.has_attribute("marker-end"),
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            markers,
            [
                (false, true),
                (false, false),
                (true, false),
                (true, true),
                (false, true)
            ]
        );
        assert_eq!(xml.matches(">流れ<").count(), 3);
        assert_eq!(
            doc.descendants()
                .filter(|n| n.has_attribute("class") && n.attribute("class") == Some("shape"))
                .count(),
            4
        );
    }

    #[test]
    fn malformed_or_unsupported_input_stays_source() {
        for source in [
            "",
            "# just a comment",
            "direction: left",
            "direction: diagonal; a",
            "a ->",
            "a: { b -> c",
            "a: \"unclosed",
            "a\n\"\"\" not closed",
            "a.shape: unknown",
            "a.shape: sequence_diagram",
            "a.shape.typo: circle",
            "a: @private.d2",
            "a.icon: https://example.org/icon.png",
            "x: |md **title** |",
            "a.style.fill: notacolor",
            "a.style.fill: url(https://example.org/paint)",
            "a -> b: { style.animated: true }",
            "a; layers: { b }",
            "a; *.style.fill: red",
        ] {
            assert!(svg(source).is_none(), "rendered {source:?}");
        }
    }

    #[test]
    fn rejects_unbounded_work_before_layout() {
        for source in [
            "a: {".repeat(4096),
            "node.".repeat(4096) + "child",
            "a -> b;".repeat(MAX_EDGES + 1),
            "a; grid-columns: 999999999999".into(),
            "a.width: inf".into(),
            "vars: { a: hi; b: ${a}${a} }; node: ${b}".into(),
            "a".repeat(256 * 1024 + 1),
        ] {
            assert!(svg(&source).is_none());
        }
    }
}
