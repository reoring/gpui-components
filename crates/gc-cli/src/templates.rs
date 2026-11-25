//! Registry-derived documentation and copying. Neither operation links the toolkit.

use gc_contract::{
    Catalog, ErrorCode, GpcError, ShowcaseMeta, Subject, TemplateDoc, TemplateListData,
    TemplateSummary, TemplateWriteData,
};
use gc_templates::{TEMPLATES, Template};
use std::{
    fs::{self, OpenOptions},
    io::Write as _,
    path::Path,
};
use syn::visit::Visit as _;

fn doc_lines(source: &str) -> impl Iterator<Item = &str> {
    source
        .lines()
        .map_while(|line| line.strip_prefix("//!"))
        .map(|line| line.strip_prefix(' ').unwrap_or(line))
}

pub(crate) fn summary(source: &str) -> String {
    doc_lines(source)
        .skip_while(|line| line.trim().is_empty())
        .take_while(|line| !line.trim().is_empty())
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn list() -> TemplateListData {
    TemplateListData {
        templates: TEMPLATES
            .iter()
            .map(|template| TemplateSummary {
                id: template.id.into(),
                title: template.title.into(),
                kind: template.kind,
                summary: summary(template.source),
            })
            .collect(),
    }
}

pub(crate) fn lookup(id: &str) -> Result<&'static Template, GpcError> {
    TEMPLATES
        .iter()
        .find(|template| template.id == id)
        .ok_or_else(|| {
            GpcError::new(
                ErrorCode::UnknownTemplate,
                format!("Unknown template: {id}"),
            )
            .with_suggestions(gc_catalog::nearest_names(
                id,
                TEMPLATES.iter().map(|template| template.id),
            ))
        })
}

pub(crate) fn detail(
    template: &Template,
    catalog: &Catalog,
    showcases: Vec<ShowcaseMeta>,
) -> Result<TemplateDoc, GpcError> {
    Ok(TemplateDoc {
        id: template.id.into(),
        title: template.title.into(),
        kind: template.kind,
        module: template.module.into(),
        summary: summary(template.source),
        docs: doc_lines(template.source).collect::<Vec<_>>().join("\n"),
        uses: uses(template.source, catalog)?,
        source: template.source.into(),
        examples: showcases
            .into_iter()
            .filter(
                |showcase| matches!(&showcase.subject, Subject::Template(id) if id == template.id),
            )
            .collect(),
    })
}

/// Resolve syntactic imports, not names mentioned in expressions, comments or string literals.
/// Unique type names also resolve re-exports; ambiguous names require an exact catalog path.
/// Macro expansions and glob contents cannot be named from this source and are not inferred.
pub(crate) fn uses(source: &str, catalog: &Catalog) -> Result<Vec<String>, GpcError> {
    let file = syn::parse_file(source).map_err(|error| {
        GpcError::new(
            ErrorCode::Unknown,
            format!("Cannot parse template source: {error}"),
        )
    })?;
    let mut imports = Imports {
        catalog,
        path: String::new(),
        names: Vec::new(),
    };
    imports.visit_file(&file);
    imports.names.sort_unstable();
    imports.names.dedup();
    Ok(imports.names.into_iter().map(str::to_owned).collect())
}

struct Imports<'a> {
    catalog: &'a Catalog,
    path: String,
    names: Vec<&'a str>,
}

impl Imports<'_> {
    fn tree(&mut self, tree: &syn::UseTree) {
        let length = self.path.len();
        match tree {
            syn::UseTree::Path(path) => {
                self.segment(&path.ident);
                self.tree(&path.tree);
            }
            syn::UseTree::Group(group) => {
                for tree in &group.items {
                    self.tree(tree);
                }
            }
            syn::UseTree::Name(name) => {
                self.segment(&name.ident);
                self.resolve();
            }
            syn::UseTree::Rename(rename) => {
                // The imported item, not its local alias (including `_`), is the component.
                self.segment(&rename.ident);
                self.resolve();
            }
            syn::UseTree::Glob(_) => {}
        }
        self.path.truncate(length);
    }

    fn segment(&mut self, ident: &syn::Ident) {
        if ident == "self" {
            return;
        }
        if !self.path.is_empty() {
            self.path.push_str("::");
        }
        use std::fmt::Write as _;
        write!(self.path, "{ident}").unwrap();
    }

    fn resolve(&mut self) {
        let Some(path) = self.path.strip_prefix("gpui_kit::component::") else {
            return;
        };
        let name = path.rsplit("::").next().unwrap();
        let mut candidates = self
            .catalog
            .components
            .iter()
            .filter(|component| component.name.rsplit("::").next() == Some(name));
        let Some(first) = candidates.next() else {
            return;
        };
        let component = if let Some(second) = candidates.next() {
            std::iter::once(first)
                .chain(std::iter::once(second))
                .chain(candidates)
                .find(|component| component.path == self.path)
        } else {
            Some(first)
        };
        if let Some(component) = component {
            self.names.push(&component.name);
        }
    }
}

impl<'ast> syn::visit::Visit<'ast> for Imports<'_> {
    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        self.tree(&item.tree);
    }
}

pub(crate) fn write(
    template: &Template,
    directory: &Path,
    force: bool,
) -> Result<TemplateWriteData, GpcError> {
    let failure = |error: std::io::Error| {
        GpcError::new(
            ErrorCode::WriteFailed,
            format!(
                "Cannot write template {} in {}: {error}",
                template.id,
                directory.display()
            ),
        )
    };
    fs::create_dir_all(directory).map_err(failure)?;
    let path = directory
        .canonicalize()
        .map_err(failure)?
        .join(format!("{}.rs", template.module));
    let path_text = path.to_str().ok_or_else(|| {
        GpcError::new(ErrorCode::WriteFailed, "Template output path is not UTF-8")
    })?;
    // create_new is the refusal check itself: no exists/open race can overwrite a user's file.
    let mut file = OpenOptions::new()
        .write(true)
        .create(force)
        .truncate(force)
        .create_new(!force)
        .open(&path)
        .map_err(|error| {
            if !force && error.kind() == std::io::ErrorKind::AlreadyExists {
                GpcError::new(
                    ErrorCode::FileExists,
                    format!(
                        "File already exists: {} (use --force to overwrite)",
                        path.display()
                    ),
                )
            } else {
                failure(error)
            }
        })?;
    file.write_all(template.source.as_bytes())
        .map_err(failure)?;
    Ok(TemplateWriteData {
        id: template.id.into(),
        module: template.module.into(),
        path: path_text.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gc_contract::{ComponentDoc, ComponentKind, KIT_VERSION, TemplateKind};

    fn catalog(entries: &[(&str, &str)]) -> Catalog {
        Catalog {
            kit_version: KIT_VERSION.into(),
            rustdoc_format_version: 61,
            components: entries
                .iter()
                .map(|(name, path)| ComponentDoc {
                    name: (*name).into(),
                    path: (*path).into(),
                    kind: ComponentKind::Element,
                    summary: String::new(),
                    docs: String::new(),
                    constructors: Vec::new(),
                    builders: Vec::new(),
                    traits: Vec::new(),
                    related: Vec::new(),
                    examples: Vec::new(),
                    templates: Vec::new(),
                })
                .collect(),
        }
    }

    #[test]
    fn use_trees_resolve_original_names_and_ignore_globs_and_noncomponents() {
        let catalog = catalog(&[
            ("Button", "gpui_kit::component::Button"),
            ("RadioGroup", "gpui_kit::component::radio::RadioGroup"),
            ("Settings", "gpui_kit::component::setting::Settings"),
            ("Tag", "gpui_kit::component::tag::Tag"),
        ]);
        let source = r#"
            use gpui_kit::{component::{
                button::{Button as PushButton, Button as _},
                radio::{RadioGroup::{self as Radios}},
                setting::Settings::{self},
                h_flex, IconName, tag::*,
            }, Window};
            use ::gpui_kit::component::Button;
            use other::Tag;
            // use gpui_kit::component::Tag;
            const TEXT: &str = "use gpui_kit::component::Tag;";
        "#;
        assert_eq!(
            uses(source, &catalog).unwrap(),
            ["Button", "RadioGroup", "Settings"]
        );
        assert_eq!(
            uses("fn f() { use gpui_kit::component::Tag; }", &catalog).unwrap(),
            ["Tag"]
        );
    }

    #[test]
    fn shared_type_names_require_exact_paths() {
        let catalog = catalog(&[
            ("Button", "gpui_kit::component::button::Button"),
            ("controls::Button", "gpui_kit::component::controls::Button"),
        ]);
        assert!(
            uses("use gpui_kit::component::Button;", &catalog)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            uses("use gpui_kit::component::controls::Button as _;", &catalog).unwrap(),
            ["controls::Button"]
        );
        assert_eq!(
            uses(
                "use gpui_kit::component::{controls::Button, button::Button};",
                &catalog
            )
            .unwrap(),
            ["Button", "controls::Button"]
        );
    }

    #[test]
    fn malformed_source_is_not_silently_reported_as_no_imports() {
        assert!(uses("use gpui_kit::{", &catalog(&[])).is_err());
    }

    #[test]
    fn module_docs_preserve_paragraphs_and_fenced_code() {
        let source = "//! First line\n//! continued.\n//!\n//! # Use\n//!\n//! ```rust\n//! let x = 1;\n//!\n//!   x\n//! ```\n\nfn f() {}\n//! Not leading\n";
        assert_eq!(summary(source), "First line continued.");
        assert_eq!(
            doc_lines(source).collect::<Vec<_>>().join("\n"),
            "First line\ncontinued.\n\n# Use\n\n```rust\nlet x = 1;\n\n  x\n```"
        );
        assert_eq!(summary("fn f() {}"), "");
        assert_eq!(doc_lines("fn f() {}\n//! Not module docs").count(), 0);
    }

    #[test]
    fn copying_refuses_existing_files_without_changing_them() {
        let directory =
            std::env::temp_dir().join(format!("gpc-template-copy-{}", std::process::id()));
        fs::create_dir(&directory).unwrap();
        let template = Template {
            id: "copy-test",
            title: "Copy test",
            kind: TemplateKind::Block,
            module: "copy_test",
            category: "Tools",
            source: "// Source stays byte for byte.\r\n",
        };
        let nested = directory.join("nested");
        let written = write(&template, &nested, false).unwrap();
        assert!(Path::new(&written.path).is_absolute());
        assert_eq!(fs::read(&written.path).unwrap(), template.source.as_bytes());
        fs::write(&written.path, b"user changes\n").unwrap();
        assert_eq!(
            write(&template, &nested, false).unwrap_err().code,
            ErrorCode::FileExists
        );
        assert_eq!(fs::read(&written.path).unwrap(), b"user changes\n");
        write(&template, &nested, true).unwrap();
        assert_eq!(fs::read(&written.path).unwrap(), template.source.as_bytes());
        assert_eq!(
            write(&template, Path::new(&written.path), true)
                .unwrap_err()
                .code,
            ErrorCode::WriteFailed
        );
        fs::remove_dir_all(directory).unwrap();
    }
}
