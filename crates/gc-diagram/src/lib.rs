//! Offline diagram rendering for GPUI Kit. Call [`render`] on a background worker with
//! a clone of the app's SVG renderer. [`to_svg`] returns the same admitted document
//! before rasterization. Both APIs take the body of a block, without Markdown delimiters.
//!
//! ```
//! use gc_diagram::{Colors, DiagramKind, render};
//! use gpui_kit::{SvgRenderer, component::Theme};
//! use std::sync::Arc;
//!
//! let renderer = SvgRenderer::new(Arc::new(()));
//! let colors = Colors::from(&Theme::default());
//! let source = r#"<svg viewBox="0 0 20 20"><circle cx="10" cy="10" r="8"/></svg>"#;
//! let image = render(DiagramKind::Svg, source, colors, &renderer);
//! assert!(image.is_some());
//! ```
//!
//! Mermaid is laid out to SVG by `mermaid-rs-renderer` with a theme built from the page's
//! palette. Every SVG, the generated one included, is then rebuilt from an allowlist: no DTD,
//! scripts, images, foreign objects or external references, bounded size, nesting and `<use>`
//! fan-out, the page's CSS variables (`var(--fg)` …) and `currentColor` resolved to the palette.
//! GPUI's own [`SvgRenderer`] rasterizes the result (system fonts with CJK fallback) at twice its
//! natural size, scaled down to fit [`MAX_RASTER`]. Any failure yields `None`: the caller keeps
//! showing the source.

#![forbid(unsafe_code)]

mod base;
pub mod canvas;
#[cfg(feature = "engines")]
mod d2;
#[cfg(feature = "engines")]
mod dot;
#[cfg(feature = "engines")]
mod drawio;
pub mod excalidraw;
#[cfg(feature = "engines")]
mod math;
#[cfg(feature = "engines")]
mod plantuml;
#[cfg(feature = "engines")]
mod vega_lite;

use std::borrow::Cow;
use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

pub use gc_diagram_model::{DiagramBlock, DiagramKind};
use gpui_kit::component::Theme;
use gpui_kit::{DevicePixels, Hsla, Pixels, RenderImage, Size, SvgRenderer, SvgSize, px, size};
#[cfg(feature = "engines")]
use mermaid_rs_renderer::layout::DiagramData;
use roxmltree::{Node, NodeType};

/// Device pixels per natural SVG pixel (retina); the caller lays the image out at half its size.
const RASTER_SCALE: f32 = 2.0;
/// Largest raster in device pixels; a bigger diagram is scaled down uniformly to fit.
const MAX_RASTER: (f32, f32) = (2048.0, 3072.0);
/// Largest natural width or height accepted, in SVG user units.
const MAX_NATURAL: f32 = 16_384.0;
const MAX_SVG_BYTES: usize = 512 * 1024;
const MAX_XML_NODES: u32 = 20_000;
const MAX_DEPTH: usize = 64;
const MAX_USES: usize = 128;
/// Nesting of `var(--x, var(--y, …))` fallbacks followed before giving up on the text colour.
const MAX_VAR_DEPTH: usize = 8;
#[cfg(feature = "engines")]
const MAX_MERMAID_BYTES: usize = 16 * 1024;

const SVG_NS: &str = "http://www.w3.org/2000/svg";
const XLINK_NS: &str = "http://www.w3.org/1999/xlink";
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

/// Fonts Mermaid measures and the SVG names, in order: Japanese-capable faces first so that
/// mixed Japanese / Latin labels measure and draw with one face on every desktop OS.
const MERMAID_FONTS: &str = "Hiragino Sans, Hiragino Kaku Gothic ProN, Noto Sans CJK JP, \
    Noto Sans JP, Yu Gothic UI, Yu Gothic, Meiryo, sans-serif";

/// Elements that make the whole diagram fail: they run code, load or embed other content.
const FORBIDDEN: &[&str] = &[
    "script",
    "image",
    "feImage",
    "foreignObject",
    "iframe",
    "embed",
    "object",
    "video",
    "audio",
    "canvas",
    "handler",
    "listener",
    // These can allocate intermediate surfaces independently of the output size.
    "pattern",
    "mask",
    "filter",
];

/// Elements kept; any other element is dropped with its subtree.
const ALLOWED: &[&str] = &[
    "svg",
    "g",
    "a",
    "defs",
    "symbol",
    "use",
    "switch",
    "path",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "text",
    "tspan",
    "textPath",
    "linearGradient",
    "radialGradient",
    "stop",
    "clipPath",
    "marker",
    "style",
];

/// The page colours a diagram is drawn with, as straight-alpha RGBA.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Colors {
    pub fg: [u8; 4],
    pub border: [u8; 4],
    pub muted: [u8; 4],
    pub accent: [u8; 4],
    pub success: [u8; 4],
    pub error: [u8; 4],
    pub warning: [u8; 4],
    pub yellow: [u8; 4],
    pub cyan: [u8; 4],
    pub surface: [u8; 4],
    pub paper: [u8; 4],
}

impl From<&Theme> for Colors {
    fn from(theme: &Theme) -> Self {
        Self {
            fg: rgba8(theme.foreground),
            border: rgba8(theme.border),
            muted: rgba8(theme.muted_foreground),
            accent: rgba8(theme.primary),
            success: rgba8(theme.success),
            error: rgba8(theme.danger),
            warning: rgba8(theme.warning),
            yellow: rgba8(theme.yellow),
            cyan: rgba8(theme.cyan),
            surface: rgba8(theme.muted),
            paper: rgba8(theme.background),
        }
    }
}

impl Colors {
    /// The colour of the page variable `name` (`--fg`, …); `None` for other names.
    fn var(&self, name: &str) -> Option<[u8; 4]> {
        Some(match name {
            "--fg" => self.fg,
            "--border" => self.border,
            "--muted" => self.muted,
            "--accent" => self.accent,
            "--success" => self.success,
            "--error" => self.error,
            "--warning" => self.warning,
            "--yellow" => self.yellow,
            "--cyan" => self.cyan,
            "--surface" => self.surface,
            "--paper" => self.paper,
            _ => return None,
        })
    }
}

/// Convert a GPUI colour to the straight-alpha channels used by [`Colors`].
pub fn rgba8(color: Hsla) -> [u8; 4] {
    let rgba = color.to_rgb();
    [rgba.r, rgba.g, rgba.b, rgba.a].map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// `color` as an SVG paint: `#rrggbb` when opaque, `rgba(…)` otherwise.
fn push_css(out: &mut String, [r, g, b, a]: [u8; 4]) {
    if a == u8::MAX {
        let _ = write!(out, "#{r:02x}{g:02x}{b:02x}");
    } else {
        let _ = write!(out, "rgba({r},{g},{b},{:.3})", f32::from(a) / 255.0);
    }
}

/// `color` without its alpha, the form Mermaid's colour arithmetic parses.
#[cfg(feature = "engines")]
fn hex([r, g, b, _]: [u8; 4]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Rasterize at twice the natural size, capped at 2048 × 3072 device pixels.
/// Returns `None` for invalid, unsafe or oversized input. Run off the main thread.
/// `Base` takes an evaluated table snapshot, never a query or a file path.
pub fn render(
    kind: DiagramKind,
    source: &str,
    colors: Colors,
    renderer: &SvgRenderer,
) -> Option<Arc<RenderImage>> {
    // The parsers and the layout are third-party code fed untrusted text: a panic is an
    // invalid diagram, not a crashed worker.
    catch_unwind(AssertUnwindSafe(|| {
        let (svg, natural) = admitted(kind, source, colors)?;
        let (width, height) = raster_size(natural);
        let parsed = renderer.parse_svg(svg.as_bytes()).ok()?;
        let exact = SvgSize::ExactSize(size(DevicePixels(width), DevicePixels(height)));
        renderer.render_parsed(&parsed, exact).ok()
    }))
    .ok()
    .flatten()
}

/// Build the SVG consumed by GPUI, including colour substitution and resource limits.
/// This admission policy targets static GPUI rendering, not embedding HTML in a browser.
pub fn to_svg(kind: DiagramKind, source: &str, colors: Colors) -> Option<String> {
    catch_unwind(|| admitted(kind, source, colors))
        .ok()
        .flatten()
        .map(|(svg, _)| svg)
}

fn admitted(kind: DiagramKind, source: &str, colors: Colors) -> Option<(String, (f32, f32))> {
    let svg = match kind {
        DiagramKind::Svg => return sanitize(source, colors),
        #[cfg(feature = "engines")]
        DiagramKind::Mermaid => mermaid_svg(source, colors)?,
        #[cfg(feature = "engines")]
        DiagramKind::Math => math::svg(source)?,
        #[cfg(feature = "engines")]
        DiagramKind::VegaLite => vega_lite::svg(source)?,
        #[cfg(feature = "engines")]
        DiagramKind::Dot => dot::svg(source)?,
        #[cfg(feature = "engines")]
        DiagramKind::D2 => d2::svg(source)?,
        #[cfg(feature = "engines")]
        DiagramKind::PlantUml => plantuml::svg(source)?,
        #[cfg(feature = "engines")]
        DiagramKind::Drawio => drawio::svg(source)?,
        DiagramKind::Canvas => canvas::svg(source)?,
        DiagramKind::Excalidraw => excalidraw::svg(source)?,
        DiagramKind::Base => base::svg(source)?,
        #[cfg(not(feature = "engines"))]
        _ => return None,
    };
    sanitize(&svg, colors)
}

/// Logical display size of a diagram returned by [`render`], after the raster cap.
pub fn display_size(image: &RenderImage) -> Size<Pixels> {
    let dimensions = image.size(0);
    size(
        px(dimensions.width.0 as f32 / RASTER_SCALE),
        px(dimensions.height.0 as f32 / RASTER_SCALE),
    )
}

/// Device-pixel size of the raster for a natural (user-unit) size: [`RASTER_SCALE`] times it,
/// scaled down uniformly to fit [`MAX_RASTER`].
fn raster_size((width, height): (f32, f32)) -> (i32, i32) {
    let scale = RASTER_SCALE
        .min(MAX_RASTER.0 / width)
        .min(MAX_RASTER.1 / height);
    let px = |v: f32| ((v * scale).round() as i32).max(1);
    (px(width), px(height))
}

/// Lays a Mermaid diagram out to SVG in the page's colours.
#[cfg(feature = "engines")]
fn mermaid_svg(source: &str, colors: Colors) -> Option<String> {
    const MAX_MERMAID_NODES: usize = 300;
    const MAX_MERMAID_EDGES: usize = 600;
    use mermaid_rs_renderer::{
        LayoutConfig, ParseError, compute_layout, parse_mermaid, parse_mermaid_strict, render_svg,
        validator,
    };

    if source.len() > MAX_MERMAID_BYTES {
        return None;
    }
    let parsed = match parse_mermaid_strict(source) {
        Ok(parsed) => parsed,
        Err(ParseError::UnexpectedToken {
            found, expected, ..
        }) if expected == "node identifier"
            && found.starts_with("<<")
            && found.ends_with(">>")
            && found.len() > 4 =>
        {
            // 0.3.1 mistakes leading stereotypes for arrows. Revalidate every other
            // line, then parse the original so class labels keep their stereotypes.
            let mut masked = String::with_capacity(source.len());
            for line in source.split_inclusive('\n') {
                let trimmed = line.trim_start();
                if trimmed.starts_with("<<") && trimmed.contains(">>") {
                    masked.push('\n');
                } else {
                    masked.push_str(line);
                }
            }
            validator::validate(&masked).ok()?;
            parse_mermaid(source).ok()?
        }
        Err(_) => return None,
    };
    let graph = &parsed.graph;
    if graph.nodes.len() > MAX_MERMAID_NODES || graph.edges.len() > MAX_MERMAID_EDGES {
        return None;
    }
    let theme = mermaid_theme(colors);
    let config = LayoutConfig::default();
    let layout = compute_layout(graph, &theme, &config);
    // The renderer's own "syntax error" picture is not the diagram: keep the source.
    if matches!(layout.diagram, DiagramData::Error(_)) {
        return None;
    }
    Some(render_svg(&layout, &theme, &config))
}

/// Mermaid's modern theme recoloured from the palette: `fg` text and edges, `surface` nodes with
/// `accent` borders, no background of its own (the page shows through).
#[cfg(feature = "engines")]
fn mermaid_theme(colors: Colors) -> mermaid_rs_renderer::Theme {
    let fg = hex(colors.fg);
    let border = hex(colors.border);
    let muted = hex(colors.muted);
    let accent = hex(colors.accent);
    let warning = hex(colors.warning);
    // The page's code surface can be a translucent accent. Dropping the alpha
    // makes Crystal's node backgrounds solid purple instead of a light tint.
    let mut surface = String::new();
    push_css(&mut surface, colors.surface);
    let slices = [
        accent.clone(),
        hex(colors.success),
        warning.clone(),
        hex(colors.error),
        muted.clone(),
        border.clone(),
    ];
    mermaid_rs_renderer::Theme {
        font_family: MERMAID_FONTS.to_string(),
        primary_color: surface.clone(),
        primary_text_color: fg.clone(),
        primary_border_color: accent.clone(),
        line_color: fg.clone(),
        secondary_color: surface.clone(),
        tertiary_color: surface.clone(),
        edge_label_background: surface.clone(),
        cluster_background: surface.clone(),
        cluster_border: border.clone(),
        background: "none".to_string(),
        sequence_actor_fill: surface.clone(),
        sequence_actor_border: accent,
        sequence_actor_line: muted,
        sequence_note_fill: surface.clone(),
        sequence_note_border: warning,
        sequence_activation_fill: surface,
        sequence_activation_border: border.clone(),
        text_color: fg.clone(),
        pie_colors: std::array::from_fn(|i| slices[i % slices.len()].clone()),
        pie_title_text_color: fg.clone(),
        pie_section_text_color: fg.clone(),
        pie_legend_text_color: fg,
        pie_stroke_color: border.clone(),
        pie_outer_stroke_color: border,
        ..mermaid_rs_renderer::Theme::modern()
    }
}

/// Rebuilds `svg` from its allowed elements and attributes with the palette substituted, and
/// returns it with its natural size in user units; `None` when it is not a well-formed,
/// self-contained SVG of a bounded size. Both the input and the rebuilt bytes, which GPUI's
/// renderer parses (with usvg's default `<image>` resolver), pass [`validate`].
fn sanitize(svg: &str, colors: Colors) -> Option<(String, (f32, f32))> {
    if svg.len() > MAX_SVG_BYTES {
        return None;
    }
    let options = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: MAX_XML_NODES,
    };
    let doc = roxmltree::Document::parse_with_options(svg, options).ok()?;
    validate(&doc)?;
    let natural = natural_size(doc.root_element())?;
    let mut out = String::with_capacity(svg.len() + 128);
    write_element(&mut out, doc.root_element(), &colors, 0)?;
    if out.len() > MAX_SVG_BYTES {
        return None;
    }
    validate(&roxmltree::Document::parse_with_options(&out, options).ok()?)?;
    Some((out, natural))
}

/// Whether `doc` is a self-contained SVG: an `svg` root; no element, in any namespace, that runs
/// code or loads or embeds content ([`FORBIDDEN`]); every reference (`href` other than a link's,
/// `url(…)` in attributes and style sheets) inside the document; no `@import`; and bounded
/// `<use>` expansion.
fn validate(doc: &roxmltree::Document) -> Option<()> {
    let root = doc.root_element();
    if root.tag_name().name() != "svg" || !is_svg_ns(root.tag_name().namespace()) {
        return None;
    }
    // resvg keeps each isolated group's intermediate pixmap until its children finish.
    // Restrict isolation to shallow, individually specified layers, not CSS selectors.
    let mut layers = 0;
    for node in doc.descendants() {
        if node.is_text() {
            let text = node.text().unwrap_or_default();
            let in_style = node
                .parent_element()
                .is_some_and(|parent| parent.tag_name().name() == "style");
            if in_style
                && (find_ascii_ci(text, "@import").is_some()
                    || !local_urls_only(text)
                    || layer_style(text))
            {
                return None;
            }
            continue;
        }
        if !node.is_element() {
            continue;
        }
        let name = node.tag_name().name();
        if FORBIDDEN.contains(&name) {
            return None;
        }
        if name != "a"
            && (node.attribute("href").is_some() && node.attribute((XLINK_NS, "href")).is_some()
                || href(node).is_some_and(|href| !href.trim_start().starts_with('#')))
        {
            return None;
        }
        if !node.attributes().all(|attr| {
            local_urls_only(attr.value())
                && attr.name() != "filter"
                && (attr.name() != "style" || find_ascii_ci(attr.value(), "filter").is_none())
        }) {
            return None;
        }
        if isolated(node) {
            layers += 1;
            if layers > 64 || node.ancestors().filter(|&n| isolated(n)).take(3).count() > 2 {
                return None;
            }
        }
    }
    check_uses(doc)
}

fn isolated(node: Node) -> bool {
    node.attributes().any(|attr| match attr.name() {
        "opacity" | "clip-path" | "mix-blend-mode" | "isolation" => true,
        "style" => layer_style(attr.value()),
        _ => false,
    })
}

fn layer_style(style: &str) -> bool {
    [
        "opacity",
        "clip-path",
        "mix-blend-mode",
        "isolation",
        "filter",
    ]
    .iter()
    .any(|property| find_ascii_ci(style, property).is_some())
}

/// SVG elements are in the SVG namespace; a hand-written root without `xmlns` is accepted too.
fn is_svg_ns(namespace: Option<&str>) -> bool {
    matches!(namespace, None | Some(SVG_NS))
}

/// `href` or `xlink:href`.
fn href<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    node.attribute("href")
        .or_else(|| node.attribute((XLINK_NS, "href")))
}

fn is_use(node: &Node) -> bool {
    node.is_element() && node.tag_name().name() == "use"
}

/// Bounds `<use>` expansion: few of them, none instancing content that holds another `<use>`
/// (nested instancing multiplies; usvg only stops self-reference).
fn check_uses(doc: &roxmltree::Document) -> Option<()> {
    let mut count = 0;
    for node in doc.descendants().filter(is_use) {
        count += 1;
        if count > MAX_USES {
            return None;
        }
        let Some(id) = href(node).and_then(|href| href.trim().strip_prefix('#')) else {
            continue;
        };
        let target = doc
            .descendants()
            .find(|candidate| candidate.attribute("id") == Some(id));
        if target.is_some_and(|target| target.descendants().any(|node| is_use(&node))) {
            return None;
        }
    }
    Some(())
}

/// Writes `node` and its allowed descendants to `out` (a [`validate`]d document); `None` aborts
/// the whole diagram.
fn write_element(out: &mut String, node: Node, colors: &Colors, depth: usize) -> Option<()> {
    if depth > MAX_DEPTH {
        return None;
    }
    let name = node.tag_name().name();
    if !ALLOWED.contains(&name) || !is_svg_ns(node.tag_name().namespace()) {
        return Some(());
    }
    let is_root = depth == 0;
    out.push('<');
    out.push_str(name);
    if is_root {
        let _ = write!(out, " xmlns=\"{SVG_NS}\" xmlns:xlink=\"{XLINK_NS}\"");
    }
    let mut has_color = false;
    for attr in node.attributes() {
        let local = attr.name();
        let prefix = match attr.namespace() {
            None => "",
            Some(XLINK_NS) => "xlink:",
            Some(XML_NS) if local == "space" => "xml:",
            Some(_) => continue,
        };
        // Event handlers never run here; drop them rather than carry them along.
        if prefix.is_empty() && local.starts_with("on") {
            continue;
        }
        // A link is not followed when drawing.
        if name == "a" && local == "href" {
            continue;
        }
        let value = attr.value();
        has_color |= is_root && prefix.is_empty() && local == "color";
        let _ = write!(out, " {prefix}{local}=\"");
        push_escaped(out, &resolve_vars(value, colors));
        out.push('"');
    }
    // `currentColor` resolves to the page's text colour unless the SVG sets its own.
    if is_root && !has_color {
        out.push_str(" color=\"");
        push_css(out, colors.fg);
        out.push('"');
    }
    out.push('>');
    for child in node.children() {
        match child.node_type() {
            NodeType::Element => write_element(out, child, colors, depth + 1)?,
            NodeType::Text => {
                let text = child.text().unwrap_or_default();
                // Style sheets name the page's variables too.
                if name == "style" {
                    push_escaped(out, &resolve_vars(text, colors));
                } else {
                    push_escaped(out, text);
                }
            }
            _ => {}
        }
    }
    let _ = write!(out, "</{name}>");
    Some(())
}

fn escape(text: &str) -> Cow<'_, str> {
    let Some(first) = text.find(['&', '<', '>', '"', '\'']) else {
        return Cow::Borrowed(text);
    };
    let mut out = String::with_capacity(text.len() + 8);
    out.push_str(&text[..first]);
    push_escaped(&mut out, &text[first..]);
    Cow::Owned(out)
}

fn push_escaped(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
}

/// Byte offset of the first ASCII-case-insensitive occurrence of the ASCII `needle`.
fn find_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    haystack
        .as_bytes()
        .windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle.as_bytes()))
}

/// Whether every `url(…)` in `value` points into the document (`#id`).
fn local_urls_only(mut value: &str) -> bool {
    while let Some(start) = find_ascii_ci(value, "url(") {
        value = &value[start + "url(".len()..];
        let target = value.trim_start().trim_start_matches(['"', '\'']);
        if !target.starts_with('#') {
            return false;
        }
    }
    true
}

/// `value` with every `var(--name[, fallback])` replaced by the palette colour it names, its
/// fallback for other names, or the text colour when it has none.
fn resolve_vars<'a>(value: &'a str, colors: &Colors) -> Cow<'a, str> {
    if !value.contains("var(") {
        return Cow::Borrowed(value);
    }
    let mut out = String::with_capacity(value.len());
    push_resolved(&mut out, value, colors, 0);
    Cow::Owned(out)
}

fn push_resolved(out: &mut String, mut value: &str, colors: &Colors, depth: usize) {
    while let Some(start) = value.find("var(") {
        out.push_str(&value[..start]);
        let args = &value[start + "var(".len()..];
        let Some(end) = closing_paren(args) else {
            // Unbalanced: left for the SVG parser to reject as a paint.
            out.push_str(&value[start..]);
            return;
        };
        let inner = &args[..end];
        let (name, fallback) = match inner.split_once(',') {
            Some((name, fallback)) => (name.trim(), Some(fallback.trim())),
            None => (inner.trim(), None),
        };
        match (colors.var(name), fallback) {
            (Some(color), _) => push_css(out, color),
            (None, Some(fallback)) if depth < MAX_VAR_DEPTH => {
                push_resolved(out, fallback, colors, depth + 1);
            }
            _ => push_css(out, colors.fg),
        }
        value = &args[end + 1..];
    }
    out.push_str(value);
}

/// Offset of the `)` closing a group whose `(` precedes `s`.
fn closing_paren(s: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (i, byte) in s.bytes().enumerate() {
        match byte {
            b'(' => depth += 1,
            b')' if depth == 0 => return Some(i),
            b')' => depth -= 1,
            _ => {}
        }
    }
    None
}

#[derive(Clone, Copy)]
enum Length {
    Absolute(f32),
    Percent(f32),
}

/// The root's size in user units, resolved as usvg does: `width` / `height` (absolute units, or
/// percentages of the `viewBox`, 100 % when absent). Without a `viewBox` both must be absolute.
fn natural_size(root: Node) -> Option<(f32, f32)> {
    let width = length(root.attribute("width"))?;
    let height = length(root.attribute("height"))?;
    let resolve = |length: Length, basis: Option<f32>| match (length, basis) {
        (Length::Absolute(value), _) => Some(value),
        (Length::Percent(percent), Some(basis)) => Some(basis * percent / 100.0),
        (Length::Percent(_), None) => None,
    };
    let view_box = match root.attribute("viewBox") {
        Some(value) => Some(view_box_size(value)?),
        None => None,
    };
    let size = (
        resolve(width, view_box.map(|(w, _)| w))?,
        resolve(height, view_box.map(|(_, h)| h))?,
    );
    let valid = |v: f32| v.is_finite() && v > 0.0 && v <= MAX_NATURAL;
    (valid(size.0) && valid(size.1)).then_some(size)
}

/// A `width` / `height` value; `None` for units that depend on fonts or are malformed.
fn length(value: Option<&str>) -> Option<Length> {
    let Some(value) = value else {
        return Some(Length::Percent(100.0));
    };
    let value = value.trim();
    let split = value
        .find(|c: char| c.is_ascii_alphabetic() || c == '%')
        .unwrap_or(value.len());
    let number: f32 = value[..split].trim_end().parse().ok()?;
    let per_unit = match &value[split..] {
        "" | "px" => 1.0,
        "%" => return Some(Length::Percent(number)),
        "in" => 96.0,
        "cm" => 96.0 / 2.54,
        "mm" => 96.0 / 25.4,
        "pt" => 4.0 / 3.0,
        "pc" => 16.0,
        _ => return None,
    };
    Some(Length::Absolute(number * per_unit))
}

/// Width and height of a `viewBox`; `None` when malformed or empty.
fn view_box_size(value: &str) -> Option<(f32, f32)> {
    let mut numbers = value
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|part| !part.is_empty())
        .map(str::parse::<f32>);
    let mut next = || numbers.next()?.ok();
    let (_, _, width, height) = (next()?, next()?, next()?, next()?);
    if numbers.next().is_some() {
        return None;
    }
    let valid = |v: f32| v.is_finite() && v > 0.0;
    (valid(width) && valid(height)).then_some((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIGHT: Colors = Colors {
        fg: [0x1f, 0x1f, 0x24, 0xff],
        border: [0xd4, 0xd4, 0xd8, 0xff],
        muted: [0x6b, 0x6b, 0x76, 0xff],
        accent: [0x7e, 0x22, 0xce, 0xff],
        success: [0x16, 0xa3, 0x4a, 0xff],
        error: [0xdc, 0x26, 0x26, 0xff],
        warning: [0xd9, 0x77, 0x06, 0xff],
        yellow: [0xe5, 0xc7, 0x00, 0xff],
        cyan: [0x0c, 0x9d, 0xac, 0xff],
        surface: [0xf4, 0xf4, 0xf5, 0xff],
        paper: [255; 4],
    };

    const DARK: Colors = Colors {
        fg: [0xed, 0xe7, 0xf6, 0xff],
        border: [0x2e, 0x22, 0x45, 0xff],
        muted: [0xa9, 0x9b, 0xc4, 0xff],
        accent: [0xd8, 0xb4, 0xfe, 0xff],
        success: [0x4a, 0xde, 0x80, 0xff],
        error: [0xef, 0x44, 0x44, 0xff],
        warning: [0xfb, 0xbf, 0x24, 0xff],
        yellow: [0xf0, 0xd1, 0x4c, 0xff],
        cyan: [0x66, 0xd4, 0xe3, 0xff],
        surface: [0x24, 0x1a, 0x38, 0xff],
        paper: [0x1f, 0x17, 0x29, 0xff],
    };

    #[cfg(feature = "engines")]
    const CYCLE: &str = "flowchart TD
    A[AI が実際の業務を行う] --> B[成功・失敗・発見を記録]
    B --> C[知識の追加・更新を提案]
    C --> D[人間がレビュー・承認]
    D --> E[組織の正式な知識]
    E --> F[各種エージェントに提供]
    F --> A
    E --> G[出典変更・陳腐化の検出]
    G --> C
";

    #[cfg(feature = "engines")]
    const CYCLE_LABELS: &[&str] = &[
        "AI が実際の業務を行う",
        "成功・失敗・発見を記録",
        "知識の追加・更新を提案",
        "人間がレビュー・承認",
        "組織の正式な知識",
        "各種エージェントに提供",
        "出典変更・陳腐化の検出",
    ];

    const SVG: &str = r#"<svg viewBox="0 0 740 350" xmlns="http://www.w3.org/2000/svg" font-family="sans-serif" font-size="14">
  <rect x="20" y="20" width="200" height="60" rx="8" fill="var(--success)" stroke="var(--border)"/>
  <text x="120" y="110" text-anchor="middle" fill="currentColor">成功を記録する</text>
  <path d="M220 50 L320 50" stroke="var(--muted)" stroke-width="2" fill="none"/>
  <rect x="320" y="20" width="200" height="60" fill="var(--surface)" stroke="var(--accent, #888)"/>
  <text x="420" y="110" text-anchor="middle" fill="var(--fg)">改善する</text>
  <circle cx="600" cy="50" r="20" fill="var(--error)" stroke="var(--warning)"/>
  <rect x="20" y="200" width="100" height="40" fill="var(--unknown, var(--accent))"/>
</svg>"#;

    fn renderer() -> SvgRenderer {
        SvgRenderer::new(Arc::new(()))
    }

    fn css(color: [u8; 4]) -> String {
        let mut out = String::new();
        push_css(&mut out, color);
        out
    }

    fn dimensions(image: &RenderImage) -> (i32, i32) {
        let size = image.size(0);
        (size.width.0, size.height.0)
    }

    #[test]
    #[cfg(feature = "engines")]
    fn generated_diagrams_survive_svg_admission_and_paint_visible_marks() {
        let renderer = renderer();
        for (language, source) in [
            ("latex", r"\frac{1}{2}"),
            ("dot", r#"digraph { a -> b [label="確認"] }"#),
            ("d2", "a -> b: 確認"),
            ("plantuml", "@startuml\nAlice -> Bob: Hello\n@enduml"),
            (
                "vega-lite",
                r#"{"mark":"bar","data":{"values":[{"a":"A","b":1},{"a":"B","b":3}]},"encoding":{"x":{"field":"a","type":"nominal"},"y":{"field":"b","type":"quantitative"}}}"#,
            ),
            (
                "drawio",
                r#"<mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/><mxCell id="a" parent="1" vertex="1" value="Hello"><mxGeometry width="110" height="60" as="geometry"/></mxCell></root></mxGraphModel>"#,
            ),
            (
                "canvas",
                r#"{"nodes":[{"id":"a","type":"text","x":0,"y":0,"width":130,"height":60,"text":"確認"}]}"#,
            ),
            (
                "excalidraw",
                r#"{"type":"excalidraw","elements":[{"type":"ellipse","x":0,"y":0,"width":40,"height":20}]}"#,
            ),
        ] {
            let parsed =
                gc_diagram_model::markdown::collect(&format!("```{language}\n{source}\n```"));
            let block = &parsed[0];
            let image = render(block.kind, &block.source, LIGHT, &renderer)
                .unwrap_or_else(|| panic!("{language} failed SVG admission or rasterization"));
            let mut pixels = image.as_bytes(0).unwrap().as_chunks::<4>().0.iter();
            let first = pixels.next().unwrap();
            assert!(
                pixels.any(|px| px[3] != 0 && px != first),
                "{language} painted a blank picture"
            );
        }
    }

    /// The straight-alpha RGBA of the pixel at `(x, y)` (GPUI stores BGRA).
    fn pixel(image: &RenderImage, x: i32, y: i32) -> [u8; 4] {
        let (width, _) = dimensions(image);
        let bytes = image.as_bytes(0).unwrap();
        let i = ((y * width + x) * 4) as usize;
        [bytes[i + 2], bytes[i + 1], bytes[i], bytes[i + 3]]
    }

    fn close(a: [u8; 4], b: [u8; 4], tolerance: u8) -> bool {
        a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= tolerance)
    }

    /// Whether some opaque pixel of `image` is drawn in `color`.
    #[cfg(feature = "engines")]
    fn has_pixel(image: &RenderImage, color: [u8; 4]) -> bool {
        image
            .as_bytes(0)
            .unwrap()
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[3] >= 0xf0 && close([px[2], px[1], px[0], 0xff], color, 24))
    }

    #[test]
    #[cfg(feature = "engines")]
    fn japanese_cycle_flowchart_lays_out_in_page_colours() {
        for colors in [LIGHT, DARK] {
            let svg = mermaid_svg(CYCLE, colors).expect("cycle flowchart lays out");
            // Mermaid wraps labels at spaces, so each word is checked.
            for word in CYCLE_LABELS
                .iter()
                .flat_map(|label| label.split_whitespace())
            {
                assert!(svg.contains(word), "missing label text {word}");
            }
            assert!(svg.contains(&hex(colors.fg)), "text and edges use fg");
        }
    }

    #[test]
    #[cfg(feature = "engines")]
    fn japanese_cycle_flowchart_rasterizes_on_light_and_dark_pages() {
        let renderer = renderer();
        for colors in [LIGHT, DARK] {
            let image = render(DiagramKind::Mermaid, CYCLE, colors, &renderer)
                .expect("cycle flowchart renders");
            let (width, height) = dimensions(&image);
            assert!(width > 0 && height > 0, "{width}x{height}");
            assert!(width as f32 <= MAX_RASTER.0 && height as f32 <= MAX_RASTER.1);
            assert!(has_pixel(&image, colors.fg), "edges and text drawn in fg");
            assert!(
                has_pixel(&image, colors.accent),
                "node borders drawn in accent"
            );
            // No background of its own: the page shows through the corner.
            assert_eq!(pixel(&image, 0, 0)[3], 0);
        }
    }

    #[test]
    fn svg_resolves_page_variables_and_current_color() {
        let (svg, natural) = sanitize(SVG, DARK).unwrap();
        assert_eq!(natural, (740.0, 350.0));
        assert!(!svg.contains("var("), "{svg}");
        assert!(svg.contains(&format!("color=\"{}\"", css(DARK.fg))));
        for color in [
            DARK.success,
            DARK.border,
            DARK.muted,
            DARK.surface,
            DARK.accent,
            DARK.error,
            DARK.warning,
        ] {
            assert!(svg.contains(&format!("\"{}\"", css(color))), "{svg}");
        }
        assert!(svg.contains("成功を記録する") && svg.contains("改善する"));
    }

    #[test]
    fn svg_rasterizes_at_twice_its_natural_size() {
        let image = render(DiagramKind::Svg, SVG, LIGHT, &renderer()).expect("SVG renders");
        assert_eq!(dimensions(&image), (1480, 700));
        assert!(close(pixel(&image, 80, 100), LIGHT.success, 2));
        assert!(close(pixel(&image, 1200, 100), LIGHT.error, 2));
        assert_eq!(pixel(&image, 1400, 600)[3], 0);
    }

    #[test]
    #[cfg(feature = "engines")]
    fn translucent_colours_and_author_colour_are_kept() {
        let colors = Colors {
            surface: [0x10, 0x20, 0x30, 0x80],
            ..LIGHT
        };
        let image = render(
            DiagramKind::Mermaid,
            "flowchart TD\nA[Node]",
            colors,
            &renderer(),
        )
        .expect("single node");
        assert!(
            image
                .as_bytes(0)
                .unwrap()
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| {
                    close([pixel[2], pixel[1], pixel[0], pixel[3]], colors.surface, 2)
                })
        );
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" color="red"><rect width="10" height="10" fill="var(--surface)"/></svg>"#;
        let (out, _) = sanitize(svg, colors).unwrap();
        assert!(out.contains("fill=\"rgba(16,32,48,0.502)\""), "{out}");
        assert!(out.contains("color=\"red\"") && !out.contains(&css(LIGHT.fg)));
    }

    #[test]
    fn single_translucent_group_is_safe() {
        let svg =
            r#"<svg viewBox="0 0 8 8"><g opacity=".5"><rect width="8" height="8"/></g></svg>"#;
        let image = render(DiagramKind::Svg, svg, LIGHT, &renderer()).unwrap();
        assert!((126..=129).contains(&pixel(&image, 4, 4)[3]));
    }

    #[test]
    fn unsafe_svgs_are_rejected() {
        let wrap = |body: &str| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 10 10">{body}</svg>"#
            )
        };
        for body in [
            r#"<pattern width="60000" height="60000"/>"#,
            "<mask/>",
            "<filter/>",
            r#"<g opacity=".4"><g style="opacity:.4"><g opacity=".4"/></g></g>"#,
            r##"<use xlink:href="other.svg#a" href="#a"/>"##,
            "<script>alert(1)</script>",
            r#"<image href="data:image/png;base64,AAAA" width="1" height="1"/>"#,
            r#"<image xlink:href="/etc/passwd" width="1" height="1"/>"#,
            "<foreignObject><div xmlns=\"http://www.w3.org/1999/xhtml\">x</div></foreignObject>",
            r#"<filter id="f"><feImage href="x.png"/></filter>"#,
            r#"<use href="other.svg#a"/>"#,
            r#"<rect width="1" height="1" fill="url(https://example.com/a.svg#p)"/>"#,
            r#"<rect width="1" height="1" style="fill: url( 'file:///x#p')"/>"#,
            "<style>@import url(#x);</style>",
            r##"<g id="a"><use href="#b"/></g><use href="#a"/>"##,
            r##"<g id="self"><use href="#self"/></g>"##,
            // Forbidden local names in any namespace, even inside subtrees that are dropped.
            r#"<x:image xmlns:x="urn:x" href="a.png"/>"#,
            r#"<x:g xmlns:x="urn:x"><image href="a.png"/></x:g>"#,
            r#"<s:image xmlns:s="http://www.w3.org/2000/svg" href="a.png"/>"#,
            r#"<title><feImage href="a.png"/></title>"#,
        ] {
            let svg = wrap(body);
            assert!(sanitize(&svg, LIGHT).is_none(), "accepted {body}");
        }
        for svg in [
            r#"<!DOCTYPE svg [<!ENTITY x "y">]><svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"/>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg"/>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="100%" height="10"/>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="2em" height="10"/>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="100000" height="10"/>"#,
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 0 10"/>"#,
            r#"<html xmlns="http://www.w3.org/2000/svg"/>"#,
            "<svg",
            "",
        ] {
            assert!(sanitize(svg, LIGHT).is_none(), "accepted {svg}");
        }
    }

    #[test]
    fn handlers_links_and_unknown_elements_are_dropped() {
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><title>t</title><a href="https://example.com"><rect onclick="x()" width="1" height="1"/></a><animate attributeName="x"/><use href="#r"/><rect id="r" width="1" height="1"/></svg>"##;
        let (out, _) = sanitize(svg, LIGHT).unwrap();
        assert!(
            !out.contains("onclick") && !out.contains("example.com"),
            "{out}"
        );
        assert!(
            !out.contains("<title") && !out.contains("<animate"),
            "{out}"
        );
        assert!(out.contains("<use href=\"#r\">"), "{out}");
    }

    #[test]
    fn oversized_diagrams_scale_down_to_the_cap() {
        assert_eq!(raster_size((740.0, 350.0)), (1480, 700));
        assert_eq!(raster_size((4000.0, 100.0)), (2048, 51));
        assert_eq!(raster_size((100.0, 16000.0)), (19, 3072));
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="4000" height="100"><rect width="4000" height="100" fill="var(--fg)"/></svg>"#;
        let image = render(DiagramKind::Svg, svg, LIGHT, &renderer()).unwrap();
        assert_eq!(dimensions(&image), (2048, 51));
    }

    #[test]
    #[cfg(feature = "engines")]
    fn mermaid_class_bodies_keep_stereotypes_in_the_rendered_svg() {
        let source = "classDiagram
  class Schedule {
    <<value>>
    +makespan number
  }
  class Scheduler {
    <<interface>>
    +schedule() Schedule
  }
  Scheduler ..> Schedule";
        let svg = to_svg(DiagramKind::Mermaid, source, LIGHT).unwrap();
        let doc = roxmltree::Document::parse(&svg).unwrap();
        for label in ["<<interface>>", "<<value>>"] {
            assert!(
                doc.descendants().any(|node| node.text() == Some(label)),
                "{label}"
            );
        }
    }

    #[test]
    #[cfg(feature = "engines")]
    fn mermaid_stereotypes_do_not_hide_other_errors() {
        for source in [
            "classDiagram\n  class A {\n    <<value>>\n  }\n  --> A\n",
            "classDiagram\n  class A\n  --> A\n  <<interface>> A\n",
            "classDiagram\n  class A\n  <<interface>> A\n  click A \"unclosed\n",
            "classDiagram\n  class A {\n    <<interface\n  }\n",
            "classDiagram\n  class A {\n    <<>>\n  }\n",
            "classDiagram\n  class A\n  --> A\n",
        ] {
            assert!(
                to_svg(DiagramKind::Mermaid, source, LIGHT).is_none(),
                "{source}"
            );
        }
    }

    #[test]
    #[cfg(feature = "engines")]
    fn mermaid_class_and_state_annotations_render() {
        for source in [
            "classDiagram\n  class Shape {\n    <<interface>>\n    +area() number\n  }\n",
            "classDiagram\n  class Shape\n  <<interface>> Shape\n",
            "classDiagram\n  class Shape {\n    +area() number\n  }\n",
            "stateDiagram-v2\n  state c <<choice>>\n  [*] --> c\n",
        ] {
            assert!(
                render(DiagramKind::Mermaid, source, LIGHT, &renderer()).is_some(),
                "{source}"
            );
        }
    }

    #[test]
    #[cfg(feature = "engines")]
    fn invalid_diagrams_render_nothing() {
        let renderer = renderer();
        for source in ["flowchart TD\n  --> A\n", "not a diagram", ""] {
            assert!(render(DiagramKind::Mermaid, source, LIGHT, &renderer).is_none());
        }
        let huge = format!("flowchart TD\n{}", "  A --> B\n".repeat(2000));
        assert!(render(DiagramKind::Mermaid, &huge, LIGHT, &renderer).is_none());
        assert!(render(DiagramKind::Svg, "<svg><rect", LIGHT, &renderer).is_none());
    }
}
