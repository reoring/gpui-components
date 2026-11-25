use gc_contract::{
    ComponentDoc, ComponentKind, ComponentListData, Manifest, MethodDoc, RelatedKind, SearchData,
    SearchDomain,
};
use std::fmt::Write;

fn line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn kind(kind: ComponentKind) -> &'static str {
    match kind {
        ComponentKind::Element => "element",
        ComponentKind::View => "view",
    }
}

fn methods(out: &mut String, label: &str, methods: &[MethodDoc]) {
    if methods.is_empty() {
        return;
    }
    writeln!(out, "{label}:").unwrap();
    for method in methods {
        write!(out, "  {}", method.signature).unwrap();
        if !method.summary.is_empty() {
            write!(out, " — {}", line(&method.summary)).unwrap();
        }
        out.push('\n');
    }
}

pub(crate) fn component(component: &ComponentDoc) -> String {
    let mut out = format!(
        "{}\n{} [{}]\n",
        component.name,
        component.path,
        kind(component.kind)
    );
    if !component.summary.is_empty() {
        writeln!(out, "{}", line(&component.summary)).unwrap();
    }
    methods(&mut out, "Constructors", &component.constructors);
    methods(&mut out, "Builders", &component.builders);
    if !component.traits.is_empty() {
        out.push_str("Traits:\n");
        for trait_ in &component.traits {
            writeln!(
                out,
                "  {}: {}",
                trait_.name,
                trait_
                    .methods
                    .iter()
                    .map(|method| method.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
            .unwrap();
        }
    }
    if !component.related.is_empty() {
        out.push_str("Related:\n");
        for related in &component.related {
            let kind = match related.kind {
                RelatedKind::Enum => "enum",
                RelatedKind::Struct => "struct",
            };
            write!(out, "  {kind} {}", related.name).unwrap();
            if !related.variants.is_empty() {
                write!(out, ": {}", related.variants.join(", ")).unwrap();
            }
            if !related.summary.is_empty() {
                write!(out, " — {}", line(&related.summary)).unwrap();
            }
            out.push('\n');
        }
    }
    writeln!(
        out,
        "Examples: {}",
        if component.examples.is_empty() {
            "(none installed)".into()
        } else {
            component
                .examples
                .iter()
                .map(|example| example.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        }
    )
    .unwrap();
    writeln!(
        out,
        "Use `gpc component {} --json` for complete structured documentation.",
        component.name
    )
    .unwrap();
    out
}

pub(crate) fn list(data: &ComponentListData) -> String {
    let mut out = String::new();
    for component in &data.components {
        writeln!(
            out,
            "{}\t{}\t{}",
            component.name,
            kind(component.kind),
            line(&component.summary)
        )
        .unwrap();
    }
    writeln!(
        out,
        "{} components. Use `gpc component <Name> --json` for details.",
        data.components.len()
    )
    .unwrap();
    out
}

pub(crate) fn search(data: &SearchData) -> String {
    let mut out = String::new();
    for result in &data.results {
        let domain = match result.domain {
            SearchDomain::Component => "component",
            SearchDomain::Showcase => "showcase",
            SearchDomain::Template => "template",
        };
        writeln!(
            out,
            "{domain}\t{}\t{}\t{}",
            result.name,
            line(&result.summary),
            result.follow_up
        )
        .unwrap();
    }
    writeln!(
        out,
        "{} matches; {} shown. Use --json for structured results.",
        data.match_count,
        data.results.len()
    )
    .unwrap();
    out
}

pub(crate) fn manifest(data: &Manifest) -> String {
    let mut out = format!(
        "{} {} (Kit {})\n",
        data.name, data.version, data.kit_version
    );
    for command in &data.commands {
        writeln!(
            out,
            "{}\t{}\t{}",
            command.name,
            if command.external {
                "external"
            } else {
                "builtin"
            },
            line(&command.description)
        )
        .unwrap();
    }
    out.push_str(
        "Use `gpc manifest --json` for arguments, options, response types, and error codes.\n",
    );
    out
}
