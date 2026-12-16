//! Static PlantUML. Feed the UML command parsers directly: the normal `render` entry point
//! runs TIM (includes, macros, loops and built-ins) before it chooses a diagram type.

use std::rc::Rc;

use plantuml_core::classdiagram::{ClassDiagram, ClassDiagramFactory};
use plantuml_core::command::UmlSource;
use plantuml_core::descdiagram::DescriptionDiagramFactory;
use plantuml_core::diagram::{Diagram, DiagramFactory};
use plantuml_core::export::{ExportOptions, export_svg};
use plantuml_core::klimt::color::HColor;
use plantuml_core::klimt::font::{BoldAwareBounder, StringBounder};
use plantuml_core::sequencediagram::model::{Event, GroupingType};
use plantuml_core::sequencediagram::{SequenceDiagram, SequenceDiagramFactory};
use plantuml_core::text::StringLocated;

use super::{MAX_SVG_BYTES, MAX_XML_NODES, MERMAID_FONTS};

pub(super) fn svg(source: &str) -> Option<String> {
    let source = commands(source)?;
    let diagram = SequenceDiagramFactory
        .create(&source)
        .or_else(|_| ClassDiagramFactory.create(&source))
        .or_else(|_| DescriptionDiagramFactory.create(&source))
        .ok()?;
    check_layout(diagram.as_ref())?;

    let base = diagram.base();
    let skin = Rc::new(base.skin_param.clone());
    let metrics: Rc<dyn StringBounder> = Rc::new(BoldAwareBounder);
    let drawing = diagram.text_block(&metrics, &skin);
    let drawing = plantuml_core::chrome::create(drawing, base, &skin, &diagram.title());
    let mut options = ExportOptions::new(&skin, base.diagram_type, diagram.default_margins());
    options.back_color = HColor::TRANSPARENT;
    options.scale = base.scale;
    let raw = export_svg(drawing.as_ref(), metrics, &options);
    themed_svg(&raw)
}

/// Accept one complete block (or just its body in a Markdown fence). Never let a second
/// directive terminate the parse early. Embedded diagrams would re-enter the TIM pipeline.
fn commands(source: &str) -> Option<UmlSource> {
    if source.len() > 16 * 1024 || source.contains("{{") || source.contains('\0') {
        return None;
    }
    // Use the engine's own Unicode case folding and whitespace rules. In particular, a
    // sprite command can allocate its declared width × height before reading its body.
    let forbidden = plantuml_core::regex::compile(
        r"^(?:sprite|json|skinparamlocked|set[%s]+(?:namespace)?separator)(?:[%s]|$)|<style>|<img|<image|\x25[a-z_]\w*\(",
    );
    let skinparam = plantuml_core::regex::compile(r"^skinparam(?:[%s]|$)");
    // Appearance only: no arbitrary DPI, spacing, engine or wrapping settings.
    let appearance = plantuml_core::regex::compile(
        r"^skinparam[%s]+(?:(?:\w*color|componentStyle|actorStyle|shadowing)[%s]+[^{}]+|classAttributeIconSize[%s]+[0-9]{1,2})$",
    );
    let mut lines = vec![StringLocated::new("@startuml", None)];
    let mut opened = false;
    let mut closed = false;
    let mut comment = false;
    for (i, line) in source.trim_start_matches('\u{feff}').lines().enumerate() {
        if i >= 192 || line.len() > 768 || line.contains('\r') {
            return None;
        }
        let text = line.trim();
        if comment || text.starts_with("/'") {
            comment = !text.ends_with("'/");
            continue;
        }
        if text.is_empty() || text.starts_with('\'') {
            continue;
        }
        if closed {
            return None;
        }
        let command = text.split_whitespace().next()?;
        if command == "@startuml" && !opened && lines.len() == 1 {
            opened = true;
            continue;
        }
        if text == "@enduml" && opened {
            closed = true;
            continue;
        }
        if text.starts_with(['@', '!'])
            || text.starts_with("\\start")
            || text.starts_with("\\end")
            || forbidden.is_match(text).ok()?
            || (skinparam.is_match(text).ok()? && !appearance.is_match(text).ok()?)
        {
            return None;
        }
        // A dotted identifier creates every intermediate namespace, even without a package
        // declaration. Bound that expansion before constructing the model.
        if text.matches('.').count() > 24 {
            return None;
        }
        lines.push(StringLocated::new(line, None));
    }
    if comment || opened != closed || lines.len() == 1 {
        return None;
    }
    lines.push(StringLocated::new("@enduml", None));
    Some(UmlSource::from_lines(lines))
}

/// Check the actual model, including implicitly created participants, entities and packages.
/// The class/description layout passes generated IDs and empty, measured label boxes to
/// graphviz-pure, never PlantUML text as DOT. Long arrows cost extra virtual graph ranks.
fn check_layout(diagram: &dyn Diagram) -> Option<()> {
    if let Some(sequence) = diagram.as_any().downcast_ref::<SequenceDiagram>() {
        if sequence.is_incomplete()
            || sequence.is_box_pending()
            || sequence.participants().len() > 32
        {
            return None;
        }
        let mut depth = 0usize;
        for event in sequence.events() {
            if let Event::Grouping(group) = event {
                if group.grouping_type.is_start() {
                    depth += 1;
                    if depth > 12 {
                        return None;
                    }
                } else if group.grouping_type == GroupingType::End {
                    depth = depth.checked_sub(1)?;
                }
            }
        }
        return (depth == 0).then_some(());
    }
    let graph = &diagram.as_any().downcast_ref::<ClassDiagram>()?.cuca;
    let nodes = graph.quarks();
    if nodes.len() > 49 || graph.links().len() > 64 || graph.current_group() != graph.root_group() {
        return None;
    }
    let mut groups = 0;
    let mut entities = 0;
    for node in &nodes {
        if !node.is_root()
            && let Some(entity) = node.data()
        {
            entities += 1;
            groups += usize::from(entity.is_group());
        }
    }
    if entities == 0 || groups > 8 {
        return None;
    }
    let mut ranks = 0;
    for edge in graph.links() {
        let length = edge.length();
        if !(1..=8).contains(&length) {
            return None;
        }
        ranks += length;
    }
    (ranks <= 128).then_some(())
}

/// The backend emits inline stroke styles, presentation attributes and optional SVG filters
/// for shadows. Edit only those XML ranges, never matching colours or markup in a label.
/// The shared SVG allowlist still runs over the result before rasterisation.
fn themed_svg(raw: &str) -> Option<String> {
    if raw.len() > MAX_SVG_BYTES {
        return None;
    }
    let doc = roxmltree::Document::parse_with_options(
        raw,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: MAX_XML_NODES,
        },
    )
    .ok()?;
    let root = doc.root_element();
    super::natural_size(root)?;
    let mut out = String::with_capacity(raw.len());
    let mut cursor = 0;
    let mut drawn = false;
    for node in root.descendants().filter(roxmltree::Node::is_element) {
        let tag = node.tag_name().name();
        if node.range().start < cursor {
            continue;
        }
        if tag == "filter" {
            out.push_str(&raw[cursor..node.range().start]);
            cursor = node.range().end;
            continue;
        }
        drawn |= matches!(tag, "rect" | "ellipse" | "line" | "path" | "polygon");
        for attr in node.attributes() {
            let mut range = attr.range_value();
            let value = &raw[range.clone()];
            let replacement = match attr.name() {
                "filter" => {
                    range = attr.range();
                    ""
                }
                "width" | "height" if node == root => value.strip_suffix("px")?,
                "style" if node == root => {
                    range = attr.range();
                    ""
                }
                "font-family" if value == "sans-serif" => MERMAID_FONTS,
                "fill" => match value {
                    "#000" | "#181818" | "#222" => "currentColor",
                    "#888" => "var(--muted)",
                    "#FFF" | "#F1F1F1" | "#E2E2F0" | "#EEE" | "#DDD" | "#FEFFDD" => {
                        "var(--surface)"
                    }
                    _ => continue,
                },
                "style" => {
                    let Some(stroke) = value
                        .strip_prefix("stroke:")
                        .and_then(|s| s.split(';').next())
                    else {
                        continue;
                    };
                    if !matches!(stroke, "#181818" | "#000" | "#222") {
                        continue;
                    }
                    range.start += "stroke:".len();
                    range.end = range.start + stroke.len();
                    match tag {
                        "rect" | "ellipse" => "var(--accent)",
                        _ => "currentColor",
                    }
                }
                _ => continue,
            };
            out.push_str(&raw[cursor..range.start]);
            out.push_str(replacement);
            cursor = range.end;
        }
    }
    out.push_str(&raw[cursor..]);
    (drawn && out.len() <= MAX_SVG_BYTES).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(source: &str, kind: &str, labels: &[&str]) -> String {
        let svg = svg(source).expect("render PlantUML");
        let doc = roxmltree::Document::parse(&svg).unwrap();
        super::super::validate(&doc).expect("self-contained static SVG");
        let root = doc.root_element();
        assert_eq!(root.attribute("data-diagram-type"), Some(kind));
        let width = root.attribute("width").unwrap().parse::<u32>().unwrap();
        let height = root.attribute("height").unwrap().parse::<u32>().unwrap();
        assert!(width > 0 && height > 0);
        assert_eq!(
            root.attribute("viewBox").unwrap(),
            format!("0 0 {width} {height}")
        );
        for label in labels {
            assert!(
                doc.descendants()
                    .any(|n| n.has_tag_name("text") && n.text() == Some(*label)),
                "missing {label}"
            );
        }
        svg
    }

    #[test]
    fn sequence_keeps_aliases_japanese_and_message_order() {
        let svg = picture(
            "@startuml\n' request\nparticipant \"利用者\" as User\nparticipant API\n\
             User -> API : 検索\nactivate API\nAPI --> User : 結果\ndeactivate API\n@enduml",
            "SEQUENCE",
            &["利用者", "API", "検索", "結果"],
        );
        assert!(svg.find("検索").unwrap() < svg.find("結果").unwrap());
        assert!(svg.contains("stroke-dasharray:"));
        assert!(svg.contains(MERMAID_FONTS));
        assert!(svg.contains("var(--surface)") && svg.contains("currentColor"));
    }

    #[test]
    fn class_members_and_inheritance_are_not_sequence_messages() {
        let svg = picture(
            "@startuml\nclass Animal {\n+ int age\n- sleep()\n}\nclass Cat\nAnimal <|-- Cat : extends\n@enduml",
            "CLASS",
            &["Animal", "Cat", "int age", "sleep()", "extends"],
        );
        assert!(svg.contains("data-link-type=\"extension\""));
        assert!(svg.contains("data-visibility-modifier=\"PRIVATE_METHOD\""));
        assert!(svg.contains("<polygon"));
    }

    #[test]
    fn use_cases_and_components_have_named_relationships() {
        let cases = picture(
            "@startuml\nleft to right direction\nactor Visitor\nusecase \"Checkout\" as Pay\nVisitor --> Pay : submits\n@enduml",
            "DESCRIPTION",
            &["Visitor", "Checkout", "submits"],
        );
        assert!(cases.contains("<ellipse"));
        let components = picture(
            "@startuml\ncomponent [Client] as C\ncomponent [Server] as S\nC ..> S : requests\n@enduml",
            "DESCRIPTION",
            &["Client", "Server", "requests"],
        );
        assert!(components.contains("stroke-dasharray:"));
    }

    #[test]
    fn rejects_incomplete_blocks_expansion_and_external_content() {
        for source in [
            "@startuml\n@enduml",
            "@startuml\nA -> B",
            "A -> B\n@enduml",
            "@startuml\nA -> B\n@enduml\n@startuml\nA -> B\n@enduml",
            "@startuml\nA -> B\n???\n@enduml",
            "alt foo\nA -> B",
            "A -> B\n!include /tmp/private",
            " !includeurl https://example.org\nA -> B",
            "!include <C4/C4_Container>\nA -> B",
            "!while true\nA -> B\n!endwhile",
            "A -> B : %getenv(\"HOME\")",
            "A -> B : <img:file:///tmp/private>",
            "sprite $x [2x2/16] {\n0F\nF0\n}\nA -> B",
            "ſprite $x [2x2/16] {\n0F\nF0\n}\nA -> B",
            "skinparam dpi 100000\nA -> B",
            "set namespaceSeparator /\nclass Foo/Bar",
            "note over A\n{{\nA -> B\n}}\nend note",
        ] {
            assert!(svg(source).is_none(), "{source}");
        }
    }

    #[test]
    fn bounds_implicit_entities_and_layout_expansion() {
        let messages = (0..33)
            .map(|i| format!("Sender -> P{i}\n"))
            .collect::<String>();
        assert!(svg(&messages).is_none());
        let classes = (0..49).map(|i| format!("class C{i}\n")).collect::<String>();
        assert!(svg(&classes).is_none());
        assert!(svg("class A\nA ------------------------------------> B").is_none());
        assert!(svg(&"A -> B\n".repeat(193)).is_none());
    }
}
