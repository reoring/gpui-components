use gc_contract::{
    ComponentDoc, ComponentKind, ComponentListData, Manifest, MethodDoc, RelatedKind, SearchData,
    SearchDomain, TemplateDoc, TemplateKind, TemplateListData, TemplateWriteData,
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
        "Templates: {}",
        if component.templates.is_empty() {
            "(none)".into()
        } else {
            component.templates.join(", ")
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
            SearchDomain::Theme => "theme",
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

fn template_kind(kind: TemplateKind) -> &'static str {
    match kind {
        TemplateKind::Page => "page",
        TemplateKind::Overlay => "overlay",
        TemplateKind::Block => "block",
    }
}

pub(crate) fn template_list(data: &TemplateListData) -> String {
    let mut out = String::new();
    for template in &data.templates {
        writeln!(
            out,
            "{}\t{}\t{}",
            template.id,
            template_kind(template.kind),
            template.summary
        )
        .unwrap();
    }
    out
}

pub(crate) fn template(template: &TemplateDoc) -> String {
    let mut out = format!(
        "{}\n{} [{}]\n{}\nUses: {}\n",
        template.id,
        template.title,
        template_kind(template.kind),
        template.summary,
        if template.uses.is_empty() {
            "(none)".into()
        } else {
            template.uses.join(", ")
        }
    );
    if template.examples.is_empty() {
        out.push_str("Examples: (none installed)\n");
    } else {
        out.push_str("Examples:\n");
        for example in &template.examples {
            writeln!(out, "  {} — gpc render {}", example.id, example.id).unwrap();
        }
    }
    if let Some(section) = use_section(&template.docs) {
        writeln!(out, "\n{}\n", section.trim_end()).unwrap();
    }
    writeln!(
        out,
        "Copy with `gpc template {} --out <dir>`; add `mod {};` to the parent module.",
        template.id, template.module
    )
    .unwrap();
    out
}

/// Only top-level Markdown headings outside fences delimit the manual's Use section.
fn use_section(docs: &str) -> Option<&str> {
    let mut start = None;
    let mut offset = 0;
    let mut fence = None;
    for line in docs.split_inclusive('\n') {
        let trimmed = line.trim();
        let marker = trimmed.as_bytes().first().copied();
        let fence_length = trimmed
            .bytes()
            .take_while(|byte| Some(*byte) == marker)
            .count();
        if let Some((open_marker, open_length)) = fence {
            if marker == Some(open_marker)
                && fence_length >= open_length
                && trimmed[fence_length..].is_empty()
            {
                fence = None;
            }
        } else if matches!(marker, Some(b'`' | b'~')) && fence_length >= 3 {
            fence = Some((marker.unwrap(), fence_length));
        } else if trimmed == "# Use" {
            start.get_or_insert(offset);
        } else if trimmed.starts_with("# ") && start.is_some() {
            return start.map(|start| &docs[start..offset]);
        }
        offset += line.len();
    }
    start.map(|start| &docs[start..])
}

pub(crate) fn template_write(data: &TemplateWriteData) -> String {
    format!("{}\nmod {};\n", data.path, data.module)
}

pub(crate) fn theme_list(data: &gc_contract::ThemeListData) -> String {
    let mut out = String::new();
    for theme in &data.themes {
        writeln!(
            out,
            "{}\t{}\t{}",
            theme.id,
            theme.title,
            line(&theme.summary)
        )
        .unwrap();
    }
    out
}

pub(crate) fn theme(theme: &gc_contract::ThemeDoc) -> String {
    format!(
        "{title}\n{summary}\nAuthor: {author}\nFonts: {font} (UI), {mono} (monospace)\nRadius: {radius} px\nVariants: {title} Light, {title} Dark\nCopy with `gpc theme {id} --out <dir>`.\n\
         Load after gpui_kit::init(cx), with the fonts registered:\n\
         use std::rc::Rc;\n\
         use gpui_kit::component::{{Theme, ThemeMode, ThemeSet}};\n\
         let set: ThemeSet = serde_json::from_str(include_str!(\"{id}.json\"))?;\n\
         let light = set.themes.iter().find(|v| !v.mode.is_dark()).cloned().ok_or(\"missing light variant\")?;\n\
         let dark = set.themes.iter().find(|v| v.mode.is_dark()).cloned().ok_or(\"missing dark variant\")?;\n\
         Theme::global_mut(cx).light_theme = Rc::new(light);\n\
         Theme::global_mut(cx).dark_theme = Rc::new(dark);\n\
         Theme::change(ThemeMode::Light, None, cx);\n",
        title = theme.title,
        summary = theme.summary,
        author = theme.author.as_deref().unwrap_or("(unspecified)"),
        font = theme.font_family,
        mono = theme.mono_font_family,
        radius = theme.radius,
        id = theme.id,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn use_section_keeps_subheadings_and_code_but_not_adaptation_notes() {
        let docs = "Summary\n\n# Use\n\n```rust\n# Hidden code line\n```\n## Mount\nbody\n\n# Adapt\nchange this\n";
        assert_eq!(
            use_section(docs),
            Some("# Use\n\n```rust\n# Hidden code line\n```\n## Mount\nbody\n\n")
        );
        assert_eq!(use_section("```\n# Use\n```\n"), None);
        assert_eq!(
            use_section("# Use\n~~~\n# Adapt\n~~~\n"),
            Some("# Use\n~~~\n# Adapt\n~~~\n")
        );
        assert_eq!(use_section("Summary only"), None);
    }
}
