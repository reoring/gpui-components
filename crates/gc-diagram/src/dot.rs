//! DOT syntax and attribute scoping come from Graphviz's Rust parser. Only geometry and plain
//! labels cross into the layout engine: no Graphviz image/file loaders or plugin execution.

mod draw;

use graphlay::{
    Direction, Edge, Graph, Layout, LayoutOptions, Node, NodeId, RankConstraint, RoutingStyle,
    Shape, Size,
};
use graphviz_pure_core::{AttrMap, Graph as Dot, GraphKind, LabelSubstContext, TextLabelLayout};
use graphviz_pure_parser::{Lexer, TokenKind};

const MAX_NODES: usize = 128;
const MAX_EDGES: usize = 256;
const MAX_SUBGRAPHS: usize = 64;

pub(super) fn svg(source: &str) -> Option<String> {
    let dot = parse(source)?;
    let diagram = Diagram::layout(&dot)?;
    draw::svg(&dot, &diagram)
}

/// The parser materialises Cartesian products (`a,b -> { c d }`) and copies scoped defaults
/// into each object. Bound that work *before* parsing, using the parser's own lexer so comments,
/// escapes, and quoted punctuation cannot hide a level or an endpoint. A subgraph may reopen,
/// so charge it for all identifiers in subgraphs, not just the ones in its last declaration.
fn parse(source: &str) -> Option<Dot> {
    use TokenKind::*;
    if source.len() > 256 * 1024 || source.contains('\0') {
        return None;
    }
    let mut lexer = Lexer::new(source);
    let (mut depth, mut groups, mut attributes) = (0usize, 0, false);
    let (mut defaults, mut default_keys, mut statement_keys) = (false, 0, 0);
    let (mut identifiers, mut nested, mut commas, mut bytes) = (0usize, 0usize, 0usize, 0usize);
    let mut operators = [0usize; 3];
    let mut prev = Eof;
    let mut left_group = false;
    for _ in 0..8192 {
        let tok = lexer.next_token().ok()?.kind;
        if matches!(tok, Eof) {
            if depth != 0 || attributes || !matches!(prev, RBrace) {
                return None;
            }
            let list = 1 + commas;
            let work = operators[0] * list * list
                + operators[1] * list * nested
                + operators[2] * nested * nested;
            if work > 2 * MAX_EDGES {
                return None;
            }
            let graph = graphviz_pure_parser::parse_dot(source).ok()?;
            return (!graph.nodes.is_empty()
                && graph.nodes.len() <= MAX_NODES
                && graph.edges.len() <= MAX_EDGES)
                .then_some(graph);
        }
        if depth == 0 && groups != 0 {
            return None;
        }
        if matches!(prev, Arrow | DashDash) {
            let right_group = matches!(tok, LBrace | Subgraph);
            operators[usize::from(left_group) + usize::from(right_group)] += 1;
        }
        match &tok {
            LBrace => {
                depth += 1;
                groups += 1;
                if depth > 13 || groups > MAX_SUBGRAPHS + 1 {
                    return None;
                }
            }
            RBrace => depth = depth.checked_sub(1)?,
            LBracket if !attributes => {
                attributes = true;
                // Consecutive [..][..] blocks are a single attribute list. Defaults
                // accumulate across statements and can be cloned into every object.
                if !matches!(prev, RBracket) {
                    defaults = matches!(prev, Graph | Node | Edge | Equals);
                    statement_keys = 0;
                }
            }
            Equals if attributes => {
                statement_keys += 1;
                if defaults {
                    default_keys += 1;
                }
                if statement_keys > 64 || default_keys > 128 {
                    return None;
                }
            }
            RBracket if attributes => attributes = false,
            LBracket | RBracket | Html(_) | Other(_) => return None,
            Comma if !attributes => commas += 1,
            Arrow | DashDash => left_group = matches!(prev, RBrace),
            Ident(s) | Quoted(s) => {
                bytes += s.len();
                if !attributes {
                    identifiers += 1;
                    nested += usize::from(depth > 1);
                }
                if bytes > 32 * 1024 || identifiers > 768 {
                    return None;
                }
            }
            _ => {}
        }
        prev = tok;
    }
    None
}

fn attr<'a>(attrs: &'a AttrMap, name: &str) -> &'a str {
    attrs.get(name).map_or("", String::as_str)
}

fn number(attrs: &AttrMap, key: &str, fallback: f64, min: f64, max: f64) -> f64 {
    attr(attrs, key)
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite())
        .unwrap_or(fallback)
        .clamp(min, max)
}

struct Label<'a> {
    attrs: &'a AttrMap,
    text: TextLabelLayout,
}

impl<'a> Label<'a> {
    fn new(attrs: &'a AttrMap, ctx: &LabelSubstContext<'_>) -> Option<Self> {
        let label = attrs
            .get("label")
            .map_or(if ctx.is_node { r"\N" } else { "" }, String::as_str);
        // Bound object-name substitution (a large name times many \N, \E etc.).
        let names = ctx.node_name.len()
            + ctx.graph_name.len()
            + ctx.head_name.len()
            + ctx.tail_name.len()
            + 2;
        if label.len() + label.matches('\\').count() * names > 8192 {
            return None;
        }
        let size = number(
            attrs,
            "fontsize",
            if ctx.is_edge { 13.0 } else { 15.0 },
            6.0,
            64.0,
        );
        let mut text =
            graphviz_pure_core::measure_multiline_label_with_context(label, ctx, "Helvetica", size);
        if text.lines.len() > 64 {
            return None;
        }
        // Graphviz's built-in metrics index bytes. A Japanese glyph takes one em, not three.
        text.width = text
            .lines
            .iter()
            .map(|line| {
                if line.text.is_ascii() {
                    line.width * 1.12
                } else {
                    line.text
                        .chars()
                        .map(|c| if c.is_ascii() { 0.62 } else { 1.0 })
                        .sum::<f64>()
                        * size
                }
            })
            .fold(0.0, f64::max);
        Some(Self { attrs, text })
    }

    fn style(&self, style: &str) -> bool {
        attr(self.attrs, "style")
            .split(',')
            .any(|v| v.trim() == style)
    }

    fn shape(&self) -> &str {
        match attr(self.attrs, "shape") {
            "" | "oval" => "ellipse",
            shape => shape,
        }
    }

    fn node(&self) -> Node {
        let mut width =
            (self.text.width + 24.0).max(72.0 * number(self.attrs, "width", 0.75, 0.0, 32.0));
        let mut height =
            (self.text.height + 16.0).max(72.0 * number(self.attrs, "height", 0.5, 0.0, 32.0));
        let shape = match self.shape() {
            "ellipse" => {
                width = width.max(self.text.width * 1.35 + 12.0);
                height = height.max(self.text.height * 1.35 + 10.0);
                Shape::Ellipse
            }
            "circle" | "doublecircle" => {
                width = width.hypot(height);
                height = width;
                Shape::Ellipse
            }
            "point" => {
                width = 72.0 * number(self.attrs, "width", 0.12, 0.02, 1.0);
                height = width;
                Shape::Ellipse
            }
            "square" => {
                width = width.max(height);
                height = width;
                Shape::Box
            }
            "diamond" => {
                width *= 1.65;
                height *= 1.6;
                Shape::Box
            }
            "cylinder" => {
                height += 14.0;
                Shape::Box
            }
            "hexagon" | "note" => {
                width += 20.0;
                Shape::Box
            }
            _ => Shape::Box,
        };
        Node {
            size: Size::new(width, height),
            shape,
            ..Node::default()
        }
    }
}

struct Diagram<'a> {
    title: Label<'a>,
    /// Graphviz node order, then clusters, outermost first.
    nodes: Vec<Label<'a>>,
    edges: Vec<Label<'a>>,
    layout: Layout,
}

impl<'a> Diagram<'a> {
    fn layout(dot: &'a Dot) -> Option<Self> {
        let attrs = &dot.graph_attrs;
        let dir = attr(attrs, "rankdir");
        let reverse = matches!(dir, "BT" | "RL");
        let mut options = LayoutOptions::layered_default();
        options.direction = if matches!(dir, "LR" | "RL") {
            Direction::LeftRight
        } else {
            Direction::TopBottom
        };
        options.limits.max_dummies = Some(1024);
        options.spacing.node_gap = 72.0 * number(attrs, "nodesep", 0.42, 0.15, 8.0);
        options.spacing.layer_gap = 72.0 * number(attrs, "ranksep", 0.75, 0.25, 8.0);
        options.routing.style = if attr(attrs, "splines") == "ortho" {
            RoutingStyle::Orthogonal
        } else {
            RoutingStyle::Diagonal
        };
        options.routing.bundle_parallel = false;

        let context = LabelSubstContext {
            graph_name: &dot.name,
            is_directed: dot.kind == GraphKind::Directed,
            is_node: false,
            ..LabelSubstContext::for_node("")
        };
        let title = Label::new(attrs, &context)?;
        let mut graph = Graph::new();
        let mut nodes = Vec::with_capacity(dot.nodes.len() + dot.subgraphs.len());
        for n in &dot.nodes {
            let label = Label::new(
                &n.attrs,
                &LabelSubstContext {
                    is_node: true,
                    node_name: &n.name,
                    ..context
                },
            )?;
            graph.nodes.push(label.node());
            nodes.push(label);
        }
        // DOT subgraphs overlap and inherit attributes. Only clusters introduce a box;
        // each successive nested cluster takes over its members from the enclosing one.
        let mut parents = vec![None; dot.subgraphs.len()];
        let mut fixed_rank = 0;
        for sub in &dot.subgraphs {
            let mut parent = parents[sub.id.0 as usize];
            if sub.is_cluster || attr(&sub.graph_attrs, "cluster") == "true" {
                let label = Label::new(
                    &sub.graph_attrs,
                    &LabelSubstContext {
                        graph_name: &sub.name,
                        ..context
                    },
                )?;
                options.spacing.compound_header =
                    options.spacing.compound_header.max(label.text.height);
                let id = NodeId(nodes.len() as u32);
                graph.nodes.push(Node {
                    parent,
                    size: Size::new(label.text.width + 32.0, label.text.height + 24.0),
                    ..Node::default()
                });
                nodes.push(label);
                parent = Some(id);
                for n in &sub.nodes {
                    graph.nodes[n.0 as usize].parent = parent;
                }
            }
            for child in &sub.subgraphs {
                parents[child.0 as usize] = parent;
            }
            let rank = match attr(&sub.graph_attrs, "rank") {
                "same" => {
                    fixed_rank += 1;
                    RankConstraint::Fixed(if reverse { -fixed_rank } else { fixed_rank })
                }
                "min" | "source" => {
                    if reverse {
                        RankConstraint::Last
                    } else {
                        RankConstraint::First
                    }
                }
                "max" | "sink" => {
                    if reverse {
                        RankConstraint::First
                    } else {
                        RankConstraint::Last
                    }
                }
                _ => continue,
            };
            for n in &sub.nodes {
                graph.nodes[n.0 as usize].rank = rank;
            }
        }

        let mut edges = Vec::with_capacity(dot.edges.len());
        let mut deferred = Vec::new();
        let mut unranked = [false; MAX_EDGES];
        for e in &dot.edges {
            let (tail, head) = (NodeId(e.tail.0), NodeId(e.head.0));
            let label = Label::new(
                &e.attrs,
                &LabelSubstContext {
                    is_edge: true,
                    tail_name: &dot.nodes[tail.index()].name,
                    head_name: &dot.nodes[head.index()].name,
                    ..context
                },
            )?;
            let mut edge = Edge::new(tail, head);
            edge.reverse_for_ranking = reverse;
            edge.weight = number(&e.attrs, "weight", 1.0, 0.01, 100.0);
            if !label.text.lines.is_empty() {
                edge.label_size = Some(Size::new(label.text.width + 10.0, label.text.height + 4.0));
            }
            let rank = graph.nodes[tail.index()].rank;
            if attr(&e.attrs, "constraint") == "false"
                || (tail != head
                    && rank != RankConstraint::Free
                    && rank == graph.nodes[head.index()].rank)
            {
                unranked[edges.len()] = true;
                deferred.push(edge);
            } else {
                graph.edges.push(edge);
            }
            edges.push(label);
        }
        let mut layout = graphlay::layout(&graph, &options).ok()?;
        if !deferred.is_empty() {
            // Edges within a fixed layer cannot participate in ranking. Route them after
            // placement, using the leaf positions without introducing another layer.
            graph.nodes.truncate(dot.nodes.len());
            for (node, place) in graph.nodes.iter_mut().zip(&layout.nodes) {
                node.position = Some(place.center);
                node.parent = None;
                node.rank = RankConstraint::Free;
            }
            graph.edges = deferred;
            let mut extra = graphlay::reroute(&graph, &options).ok()?.edges.into_iter();
            let mut ranked = layout.edges.into_iter();
            layout.edges = unranked[..edges.len()]
                .iter()
                .map(|&skip| if skip { extra.next() } else { ranked.next() })
                .collect::<Option<_>>()?;
            layout.recompute_bounds();
        }
        Some(Self {
            title,
            nodes,
            edges,
            layout,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycles_loops_scoped_defaults_and_unicode_survive_rendering() {
        let xml = svg(r##"
            digraph build {
                rankdir=LR
                subgraph cluster_jobs {
                    label="処理"
                    node [shape=box style="rounded,filled" fillcolor="#aabbcc"]
                    受付 -> 検査 [label="確認\n& 審査" color=red style=dashed]
                }
                検査 -> 終了 -> 受付
                検査 -> 検査 [label="再試行"]
            }
        "##)
        .unwrap();
        let doc = roxmltree::Document::parse(&xml).unwrap();
        super::super::validate(&doc).unwrap();
        super::super::natural_size(doc.root_element()).unwrap();
        let text: Vec<_> = doc
            .descendants()
            .filter(|n| n.has_tag_name("text"))
            .filter_map(|n| n.text())
            .collect();
        for label in ["処理", "受付", "検査", "確認", "& 審査", "終了", "再試行"] {
            assert!(text.contains(&label), "{text:?}");
        }
        assert_eq!(xml.matches("fill=\"#aabbcc\"").count(), 2);
        assert_eq!(xml.matches("<ellipse").count(), 1);
        assert_eq!(xml.matches("rotate(").count(), 4);
        assert!(xml.contains("stroke=\"#ff0000\""));
        assert!(xml.contains("stroke-dasharray=\"7 5\""));
    }

    #[test]
    fn strict_graph_merges_reversed_edges_and_has_no_implicit_arrow() {
        let xml = svg("strict graph { a -- b; b -- a [style=dotted]; }").unwrap();
        assert_eq!(xml.matches("<path").count(), 1);
        assert!(xml.contains("stroke-dasharray=\"1 4\""));
        assert!(!xml.contains("rotate("));
        let xml = svg("graph { a -- b [dir=both arrowtail=odiamond arrowhead=vee] }").unwrap();
        assert_eq!(xml.matches("rotate(").count(), 2);
    }

    #[test]
    fn rank_direction_moves_nodes_and_subgraph_endpoints_expand() {
        for dir in ["LR", "RL", "BT", "TB"] {
            let source = format!("digraph {{ rankdir={dir}; a -> {{rank=same; b c}} -> d }}");
            let dot = parse(&source).unwrap();
            let diagram = Diagram::layout(&dot).unwrap();
            let layout = &diagram.layout;
            assert_eq!(layout.edges.len(), 4);
            let axis = |i: usize| {
                let p = layout.nodes[i].center;
                if matches!(dir, "LR" | "RL") { p.x } else { p.y }
            };
            assert!((axis(1) - axis(2)).abs() < 0.01);
            if matches!(dir, "RL" | "BT") {
                assert!(axis(0) > axis(1) && axis(1) > axis(3));
            } else {
                assert!(axis(0) < axis(1) && axis(1) < axis(3));
            }
        }
    }

    #[test]
    fn edges_within_a_rank_are_routed_without_splitting_the_layer() {
        let dot = parse("digraph { {rank=same; a b} a -> b; a -> c; b -> c }").unwrap();
        let d = Diagram::layout(&dot).unwrap();
        assert_eq!(d.layout.nodes[0].center.y, d.layout.nodes[1].center.y);
        assert_eq!(d.layout.edges.len(), 3);
        assert!(d.layout.edges.iter().all(|r| r.points.len() >= 2));
    }

    #[test]
    fn text_is_not_markup_and_external_attributes_never_reach_svg() {
        let xml = svg(r#"digraph {
            a [label="\"<script>&" URL="javascript:run()" image="/etc/private"
                color="url(https://example.org)" fontname="untrusted"]
        }"#)
        .unwrap();
        let doc = roxmltree::Document::parse(&xml).unwrap();
        let text = doc.descendants().find(|n| n.has_tag_name("text")).unwrap();
        assert_eq!(text.text(), Some("\"<script>&"));
        for disallowed in [
            "<script",
            "javascript:",
            "private",
            "example.org",
            "untrusted",
        ] {
            assert!(!xml.contains(disallowed));
        }
    }

    #[test]
    fn rejects_malformed_deep_and_amplifying_inputs() {
        for bad in [
            "graph {a -> b}",
            "digraph { a -> }",
            "digraph { }",
            "graph { a } graph { b }",
        ] {
            assert!(svg(bad).is_none(), "{bad}");
        }
        assert!(
            svg(&format!(
                "digraph {}a{}",
                "{".repeat(1000),
                "}".repeat(1000)
            ))
            .is_none()
        );
        assert!(
            svg(&format!(
                "digraph {{ a [label=\"{}\"] }}",
                r"\n".repeat(500)
            ))
            .is_none()
        );
        let defaults = (0..130)
            .map(|n| format!("node [k{n}=v];"))
            .collect::<String>();
        assert!(parse(&format!("digraph {{ {defaults} a }}")).is_none());
        let ids = (0..100).map(|n| n.to_string()).collect::<Vec<_>>();
        let group = ids.join(" ");
        let list = ids.join(",");
        assert!(parse(&format!("digraph {{ {{{group}}} -> {{{group}}} }}")).is_none());
        assert!(parse(&format!("digraph {{ {list} -> {list} }}")).is_none());
        assert!(parse("digraph { a [label=\"}{->[]\"] /* } ] */ -> b }").is_none());
        assert!(parse("digraph { a [label=\"}{->[]\"] /* } ] */; a -> b }").is_some());
    }
}
