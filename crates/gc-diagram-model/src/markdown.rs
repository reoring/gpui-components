//! Diagram blocks in Markdown: closed language fences, standalone embeds and display math,
//! raw SVG and plain Mermaid flowcharts. Use [`collect`] for a document or feed an existing
//! offset stream to [`DiagramCollector`] to avoid a second Markdown pass.

use std::cell::OnceCell;
use std::ops::Range;
use std::sync::Arc;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

mod fence;
pub use fence::{FencedCode, fence_markers};

/// Markdown extensions used when identifying block boundaries.
const OPTIONS: Options = Options::ENABLE_STRIKETHROUGH
    .union(Options::ENABLE_TABLES)
    .union(Options::ENABLE_TASKLISTS)
    .union(Options::ENABLE_FOOTNOTES);

/// Largest diagram source in bytes; a larger block stays text, and the search for a raw
/// `</svg>` stops this far after its `<svg`.
pub const MAX_DIAGRAM_SOURCE_BYTES: usize = 256 * 1024;

/// Raw `<svg>` tags that close nowhere usable (each searched up to [`MAX_DIAGRAM_SOURCE_BYTES`])
/// after which a note's further raw tags are not searched.
const MAX_FAILED_SVG_SEARCHES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DiagramKind {
    Mermaid,
    Svg,
    Math,
    VegaLite,
    Dot,
    D2,
    PlantUml,
    Drawio,
    Canvas,
    Excalidraw,
    Base,
}

/// A diagram of the note.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagramBlock {
    /// Logical lines of the block (split at `\n`), fence lines included.
    pub lines: Range<usize>,
    pub kind: DiagramKind,
    /// Source without fence or math delimiters; an external diagram keeps the whole
    /// `![[…]]` so resolution is performed in the context of the displaying vault.
    pub source: Arc<str>,
}

impl DiagramKind {
    /// File references use the same formats and engines as embedded code. Ordinary
    /// image attachments (including SVG) stay on the image admission path.
    pub fn from_path(path: &str) -> Option<Self> {
        let (stem, extension) = path.rsplit_once('.')?;
        if extension.eq_ignore_ascii_case("json") {
            let (_, suffix) = stem.rsplit_once('.')?;
            return ["vega", "vl", "vega-lite"]
                .iter()
                .any(|s| suffix.eq_ignore_ascii_case(s))
                .then_some(Self::VegaLite);
        }
        let kind = fence_kind(extension)?;
        (!matches!(kind, Self::Svg | Self::Mermaid)).then_some(kind)
    }

    pub fn interactive(self) -> bool {
        matches!(self, Self::Canvas | Self::Excalidraw | Self::Base)
    }
}

impl DiagramBlock {
    pub fn attachment(&self) -> Option<&str> {
        let path = embed_target(&self.source)?;
        (DiagramKind::from_path(path) == Some(self.kind)).then_some(path)
    }
}

fn embed_target(source: &str) -> Option<&str> {
    let inner = source.strip_prefix("![[")?.strip_suffix("]]")?;
    if inner.contains(['[', ']', '\n', '\r']) {
        return None;
    }
    Some(inner.split(['|', '#']).next()?.trim())
}

/// Match the language token (the first word of the fence info string), ignoring case.
pub fn fence_kind(language: &str) -> Option<DiagramKind> {
    use DiagramKind::*;
    const FORMATS: &[(&[&str], DiagramKind)] = &[
        (&["mermaid"], Mermaid),
        (&["svg"], Svg),
        (&["math", "latex", "tex"], Math),
        (&["vega-lite", "vegalite", "vl"], VegaLite),
        (&["dot", "gv", "graphviz"], Dot),
        (&["d2"], D2),
        (&["plantuml", "puml"], PlantUml),
        (&["drawio", "draw.io"], Drawio),
        (&["canvas", "json-canvas"], Canvas),
        (&["excalidraw"], Excalidraw),
        (&["base"], Base),
    ];
    FORMATS.iter().find_map(|(names, kind)| {
        names
            .iter()
            .any(|n| n.eq_ignore_ascii_case(language))
            .then_some(*kind)
    })
}

/// The source lines for one parse. Hosts can reuse the index across tables, fences and
/// diagrams. No line scan is needed until the first block requests its source geometry.
pub struct LineIndex<'a> {
    text: &'a str,
    ranges: OnceCell<Vec<Range<usize>>>,
}

impl<'a> LineIndex<'a> {
    pub fn new(text: &'a str) -> Self {
        Self {
            text,
            ranges: OnceCell::new(),
        }
    }

    pub fn text(&self) -> &'a str {
        self.text
    }

    /// Logical line byte ranges, excluding the LF. A trailing LF starts an empty line.
    pub fn ranges(&self) -> &[Range<usize>] {
        self.ranges.get_or_init(|| {
            let mut offset = 0;
            self.text
                .split('\n')
                .map(|line| {
                    let range = offset..offset + line.len();
                    offset += line.len() + 1;
                    range
                })
                .collect()
        })
    }

    pub fn line_of(&self, offset: usize) -> usize {
        self.ranges().partition_point(|line| line.end < offset)
    }
}

/// Collect diagrams and their zero-based logical line ranges in document order.
pub fn collect(text: &str) -> Vec<DiagramBlock> {
    let mut diagrams = DiagramCollector::default();
    let mut fenced = None;
    for (event, range) in Parser::new_ext(text, OPTIONS).into_offset_iter() {
        diagrams.event(text, &event, &range);
        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(info))) => {
                let code = FencedCode::new(text, &range, info);
                if let Some(kind) = fence_kind(code.language())
                    && code.closing_marker().is_some()
                {
                    fenced = Some((kind, code, MAX_DIAGRAM_SOURCE_BYTES));
                }
            }
            Event::Text(piece) => {
                if let Some((_, code, remaining)) = &mut fenced {
                    if piece.len() > *remaining {
                        fenced = None;
                    } else {
                        *remaining -= piece.len();
                        code.pieces.push((piece, range));
                    }
                }
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some((kind, code, _)) = fenced.take()
                    && let Some(close) = code.closing_marker()
                {
                    diagrams.fence(code.open.start..close.end, kind, &code.body());
                }
            }
            _ => {}
        }
    }
    diagrams.finish(&LineIndex::new(text))
}

/// Feed all Markdown events to [`Self::event`] and supply each closed diagram fence's
/// parser-normalized body via [`Self::fence`]. This lets a highlighter share its code buffer.
#[derive(Default)]
pub struct DiagramCollector {
    found: Vec<(Range<usize>, DiagramKind, Arc<str>)>,
    /// Open quotes, lists and footnote definitions: an element inside one is not standalone.
    containers: usize,
    /// An HTML block started and its first line has not been seen yet.
    html_block_start: bool,
    /// End of the last raw SVG element; events before it belong to that element.
    svg_end: usize,
    failed_svg_searches: usize,
}

impl DiagramCollector {
    /// Use original bytes at the parser's mapped offsets. Masking Obsidian comments would
    /// erase the edges between two Mermaid `%%` line comments.
    pub fn event(&mut self, text: &str, event: &Event<'_>, range: &Range<usize>) {
        match event {
            Event::Start(Tag::BlockQuote(_) | Tag::List(_) | Tag::FootnoteDefinition(_)) => {
                self.containers += 1;
            }
            Event::End(TagEnd::BlockQuote(_) | TagEnd::List(_) | TagEnd::FootnoteDefinition) => {
                self.containers = self.containers.saturating_sub(1);
            }
            Event::Start(Tag::HtmlBlock) => self.html_block_start = true,
            // Only an HTML block's first line can open it: an `<svg>` inside `<div>` is the div's.
            Event::Html(_) => {
                if std::mem::take(&mut self.html_block_start) {
                    self.raw_svg(text, range.start);
                }
            }
            Event::InlineHtml(_) => self.raw_svg(text, range.start),
            // A code fence inside a raw element makes it no element: leave both to Markdown.
            Event::Start(
                Tag::CodeBlock(CodeBlockKind::Fenced(_)) | Tag::Heading { .. } | Tag::Table(_),
            ) => {
                if self.found.last().is_some_and(|(found, kind, _)| {
                    *kind == DiagramKind::Svg && found.contains(&range.start)
                }) {
                    self.found.pop();
                }
            }
            Event::End(TagEnd::Paragraph) => self.paragraph(text, range),
            _ => {}
        }
    }

    /// A closed fence of a diagram language; `range` runs from the opening fence to the
    /// closing one.
    pub fn fence(&mut self, range: Range<usize>, kind: DiagramKind, body: &str) {
        self.push(range, kind, body);
    }

    /// Blocks ascending by `lines.start` and non-overlapping (the earlier block wins).
    pub fn finish(mut self, index: &LineIndex<'_>) -> Vec<DiagramBlock> {
        if self.found.is_empty() {
            return Vec::new();
        }
        self.found.sort_by_key(|(range, ..)| range.start);
        let mut blocks: Vec<DiagramBlock> = Vec::with_capacity(self.found.len());
        for (range, kind, source) in self.found {
            let lines = index.line_of(range.start)..index.line_of(range.end) + 1;
            if blocks
                .last()
                .is_some_and(|last| lines.start < last.lines.end)
            {
                continue;
            }
            blocks.push(DiagramBlock {
                lines,
                kind,
                source,
            });
        }
        blocks
    }

    fn push(&mut self, range: Range<usize>, kind: DiagramKind, source: &str) {
        if source.len() > MAX_DIAGRAM_SOURCE_BYTES || source.trim().is_empty() {
            return;
        }
        let source: Arc<str> = if source.contains('\r') {
            Arc::from(source.replace("\r\n", "\n"))
        } else {
            Arc::from(source)
        };
        self.found.push((range, kind, source));
    }

    /// An `<svg>` opening tag at `at` (after optional indentation) that starts its line outside
    /// any container, through the `</svg>` closing it at the end of a line.
    fn raw_svg(&mut self, text: &str, at: usize) {
        if self.containers > 0
            || at < self.svg_end
            || self.failed_svg_searches >= MAX_FAILED_SVG_SEARCHES
        {
            return;
        }
        let tag = text.len() - text[at..].trim_start_matches([' ', '\t']).len();
        if !is_svg_open(&text.as_bytes()[tag..])
            || text[..at]
                .bytes()
                .rev()
                .find(|b| !matches!(b, b' ' | b'\t'))
                .is_some_and(|b| b != b'\n')
        {
            return;
        }
        let Some(end) = svg_element_end(text, tag) else {
            self.failed_svg_searches += 1;
            return;
        };
        self.svg_end = end;
        self.push(tag..end, DiagramKind::Svg, &text[tag..end]);
    }

    fn paragraph(&mut self, text: &str, range: &Range<usize>) {
        if self.containers > 0 || range.start < self.svg_end {
            return;
        }
        let paragraph = &text[range.clone()];
        if paragraph.contains("![[") || paragraph.contains("$$") {
            // One paragraph may contain consecutive embeds separated by soft breaks.
            // Never consume adjacent prose, inline dollar amounts or a code block.
            let mut offset = range.start;
            let mut opening = None;
            for line in paragraph.split_inclusive('\n') {
                let body = line.trim();
                let start = offset + line.len() - line.trim_start().len();
                let end = start + body.len();
                offset += line.len();
                if let Some((first, inner)) = opening {
                    if body == "$$" {
                        self.push(first..end, DiagramKind::Math, text[inner..start].trim());
                        opening = None;
                    }
                } else if body == "$$" {
                    opening = Some((start, offset));
                } else if let Some(math) =
                    body.strip_prefix("$$").and_then(|v| v.strip_suffix("$$"))
                    && !math.contains("$$")
                {
                    self.push(start..end, DiagramKind::Math, math.trim());
                } else if let Some(kind) = embed_target(body).and_then(DiagramKind::from_path) {
                    self.push(start..end, kind, body);
                }
            }
        }
        if !paragraph.starts_with("flowchart") && !paragraph.starts_with("graph") {
            return;
        }
        let body = paragraph.trim_end();
        if body.len() <= MAX_DIAGRAM_SOURCE_BYTES && is_flowchart(body) {
            self.push(
                range.start..range.start + body.len(),
                DiagramKind::Mermaid,
                body,
            );
        }
    }
}

/// `<svg` followed by whitespace, `>` or `/`, any case.
fn is_svg_open(tag: &[u8]) -> bool {
    tag.len() > 4
        && tag[0] == b'<'
        && tag[1..4].eq_ignore_ascii_case(b"svg")
        && matches!(tag[4], b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'/')
}

/// Length of a `</svg>` closing tag (whitespace allowed before `>`) at the start of `tag`.
fn svg_close_len(tag: &[u8]) -> Option<usize> {
    if tag.len() < 6 || !tag.starts_with(b"</") || !tag[2..5].eq_ignore_ascii_case(b"svg") {
        return None;
    }
    let spaces = tag[5..]
        .iter()
        .take_while(|b| b.is_ascii_whitespace())
        .count();
    (tag.get(5 + spaces) == Some(&b'>')).then_some(6 + spaces)
}

/// Length of the tag at the start of `tag`, through its `>` (quoted attribute values may hold
/// one).
fn tag_len(tag: &[u8]) -> Option<usize> {
    let mut quote = None;
    for (i, &b) in tag.iter().enumerate() {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if matches!(b, b'"' | b'\'') => quote = Some(b),
            None if b == b'>' => return Some(i + 1),
            None => {}
        }
    }
    None
}

/// End of the `</svg>` that closes the `<svg>` at `start` (nested `<svg>` elements counted,
/// comments and CDATA skipped), when only whitespace follows it on its line and it lies within
/// [`MAX_DIAGRAM_SOURCE_BYTES`]. A self-closing `<svg/>` draws nothing and is no diagram.
fn svg_element_end(text: &str, start: usize) -> Option<usize> {
    let bytes = &text.as_bytes()[..text.len().min(start + MAX_DIAGRAM_SOURCE_BYTES)];
    let skip_to = |from: usize, needle: &[u8]| {
        bytes[from..]
            .windows(needle.len())
            .position(|window| window == needle)
            .map(|i| from + i + needle.len())
    };
    let mut depth = 0usize;
    let mut i = start;
    while let Some(next) = bytes[i..].iter().position(|&b| b == b'<') {
        i += next;
        let rest = &bytes[i..];
        if rest.starts_with(b"<!--") {
            i = skip_to(i + 4, b"-->".as_slice())?;
        } else if rest.starts_with(b"<![CDATA[") {
            i = skip_to(i + 9, b"]]>".as_slice())?;
        } else if let Some(len) = svg_close_len(rest) {
            i += len;
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                let line_end = text[i..].find('\n').map_or(text.len(), |n| i + n);
                return text[i..line_end].trim().is_empty().then_some(i);
            }
        } else if is_svg_open(rest) {
            let len = tag_len(rest)?;
            if rest[..len - 1].trim_ascii_end().ends_with(b"/") {
                if depth == 0 {
                    return None;
                }
            } else {
                depth += 1;
            }
            i += len;
        } else {
            i += 1;
        }
    }
    None
}

/// A paragraph whose first line is exactly `flowchart`/`graph` and a direction, and whose other
/// lines are all flowchart statements, at least one a link: any other line (trailing prose
/// joined by a lazy continuation) keeps the paragraph text.
fn is_flowchart(body: &str) -> bool {
    let mut lines = body.lines();
    let Some(header) = lines.next() else {
        return false;
    };
    let mut words = header.split_whitespace();
    if !matches!(words.next(), Some("flowchart" | "graph"))
        || !words.next().is_some_and(|direction| {
            matches!(
                direction.strip_suffix(';').unwrap_or(direction),
                "TD" | "TB" | "BT" | "LR" | "RL"
            )
        })
        || words.next().is_some()
    {
        return false;
    }
    let mut link = false;
    for line in lines {
        let line = line.trim();
        if has_link(line) {
            link = true;
        } else if !is_statement(line) {
            return false;
        }
    }
    link
}

fn has_link(line: &str) -> bool {
    [
        "-->", "---", "-.-", ".->", "==>", "===", "--x", "--o", "~~~",
    ]
    .iter()
    .any(|link| line.contains(link))
}

/// A flowchart line without a link: a comment, a keyword statement or a node declaration
/// (`A[label]`, `B((label))`, `C{label}:::class;`). An empty line is a hidden `%%` comment.
fn is_statement(line: &str) -> bool {
    if line.is_empty() || line.starts_with("%%") || line == "end" {
        return true;
    }
    let keyword = line.split_whitespace().next().unwrap_or_default();
    if matches!(
        keyword,
        "subgraph" | "direction" | "classDef" | "class" | "style" | "linkStyle" | "click"
    ) {
        return true;
    }
    let is_id = |id: &str| {
        !id.is_empty()
            && id
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
    };
    let line = line.trim_end_matches(';');
    let (node, classed) = line
        .split_once(":::")
        .map_or((line, false), |(node, _)| (node, true));
    (classed && is_id(node))
        || node
            .find(['[', '(', '{', '>'])
            .is_some_and(|id_len| is_id(&node[..id_len]) && node.ends_with([']', ')', '}']))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parser_distinguishes_closers_from_fence_looking_body_lines() {
        for source in [
            "```dot\nx\n",
            "````dot\nx\n```\n",
            "~~~dot\nx\n```\n",
            "```dot\nx\n```text",
            "```dot\nx\n    ```",
            "```dot\nx\n\t```",
            "- ```dot\n  x\n      ```",
            "> ```dot\n> x\n>     ```",
            "```dot\n \n```",
            "```text\n$$x$$\n```",
        ] {
            assert!(collect(source).is_empty(), "{source:?}");
        }

        let text = "intro\r\n> ~~~GV,name\r\n> graph {}\r\n> ~~~~\r\n\n````TeX title\nx\n```\n````";
        let blocks = collect(text);
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].kind, DiagramKind::Dot);
        assert_eq!(blocks[0].lines, 1..4);
        assert_eq!(&*blocks[0].source, "graph {}\n");
        assert_eq!(blocks[1].kind, DiagramKind::Math);
        assert_eq!(blocks[1].lines, 5..9);
        assert_eq!(&*blocks[1].source, "x\n```\n");
    }

    #[test]
    fn oversized_fence_does_not_hide_the_next_diagram() {
        let filler = "x".repeat(MAX_DIAGRAM_SOURCE_BYTES);
        let text = format!("```mermaid\n{filler}\n```\n```puml\nA -> B\n```");
        let blocks = collect(&text);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].kind, DiagramKind::PlantUml);
        assert_eq!(blocks[0].lines, 3..6);
        assert_eq!(&*blocks[0].source, "A -> B\n");
    }

    #[test]
    fn standalone_forms_map_back_to_their_complete_lines() {
        let text = "text\n$$ x $$\n\n<svg><svg/></svg>\n\ngraph LR\nA --> B\n\n$$\ny\n$$\n";
        let blocks = collect(text);
        assert_eq!(
            blocks
                .iter()
                .map(|b| (b.lines.clone(), b.kind, b.source.as_ref()))
                .collect::<Vec<_>>(),
            [
                (1..2, DiagramKind::Math, "x"),
                (3..4, DiagramKind::Svg, "<svg><svg/></svg>"),
                (5..7, DiagramKind::Mermaid, "graph LR\nA --> B"),
                (8..11, DiagramKind::Math, "y"),
            ]
        );
        for source in [
            "text $$x$$",
            "$$\nx\n",
            "a <svg></svg>",
            "<svg><rect/></svg> trailing",
            "<svg>\n\n```text\n</svg>\n```",
            "flowchart TD\nA --> B\nmore prose",
        ] {
            assert!(collect(source).is_empty(), "{source:?}");
        }
    }
}
