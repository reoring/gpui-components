//! What the viewer lists: the templates in registry order, then the components the showcases are
//! about in the order they first appear, each with the showcases whose subject it is.

use gc_contract::TemplateKind;
use gc_showcase::{Showcase, Subject};
use gc_templates::{TEMPLATES, Template};

/// The subject of one navigation entry.
pub(crate) enum Item {
    Template(&'static Template),
    /// A Kit component, by its catalog name.
    Component(&'static str),
}

pub(crate) struct Entry {
    pub item: Item,
    /// Indices into [`Library::showcases`], in registry order. Empty for a template that no
    /// showcase mounts yet.
    pub showcases: Vec<usize>,
}

impl Entry {
    pub fn title(&self) -> &'static str {
        match self.item {
            Item::Template(template) => template.title,
            Item::Component(name) => name,
        }
    }

    pub fn is_template(&self) -> bool {
        matches!(self.item, Item::Template(_))
    }

    /// How the subject is mounted, as one lowercase word.
    pub fn kind(&self) -> &'static str {
        match self.item {
            Item::Template(template) => match template.kind {
                TemplateKind::Page => "page",
                TemplateKind::Overlay => "overlay",
                TemplateKind::Block => "block",
            },
            Item::Component(_) => "component",
        }
    }

    /// One sentence about the subject: a template's first documentation paragraph, without the
    /// template's name it opens with, since the title stands right above it.
    pub fn summary(&self) -> String {
        match self.item {
            Item::Template(template) => after_name(&summary(template.source), template.title),
            Item::Component(_) => {
                "A GPUI Kit component, used as the Kit ships it; its showcases show its variants \
                 and states."
                    .to_owned()
            }
        }
    }

    /// The `gpc` command that takes the subject further: copying a template into an
    /// application, or reading a component's API.
    pub fn command(&self) -> String {
        match self.item {
            Item::Template(template) => format!("gpc template {} --out src/", template.id),
            Item::Component(name) => format!("gpc component {name}"),
        }
    }
}

/// The registry's showcases and the entries that group them.
pub(crate) struct Library {
    pub showcases: Vec<Showcase>,
    /// Templates first, then components.
    pub entries: Vec<Entry>,
}

impl Library {
    /// A showcase whose template is not in `TEMPLATES` belongs to no entry.
    pub fn new(showcases: Vec<Showcase>) -> Self {
        let mut entries: Vec<Entry> = TEMPLATES
            .iter()
            .map(|template| Entry {
                item: Item::Template(template),
                showcases: (0..showcases.len())
                    .filter(|&ix| showcases[ix].subject == Subject::Template(template.id))
                    .collect(),
            })
            .collect();
        for (ix, showcase) in showcases.iter().enumerate() {
            let Subject::Component(name) = showcase.subject else {
                continue;
            };
            match entries
                .iter_mut()
                .find(|entry| matches!(entry.item, Item::Component(other) if other == name))
            {
                Some(entry) => entry.showcases.push(ix),
                None => entries.push(Entry {
                    item: Item::Component(name),
                    showcases: vec![ix],
                }),
            }
        }
        Self { showcases, entries }
    }

    pub fn showcase_index(&self, id: &str) -> Option<usize> {
        self.showcases.iter().position(|showcase| showcase.id == id)
    }

    pub fn template_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.is_template())
            .count()
    }
}

/// The first paragraph of a module's `//!` documentation, on one line.
pub(crate) fn summary(source: &str) -> String {
    source
        .lines()
        .map_while(|line| line.strip_prefix("//!"))
        .map(str::trim)
        .skip_while(|line| line.is_empty())
        .take_while(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// `text` without the `name: ` it opens with (any letter case), its first letter capitalised:
/// `Find bar: a search input…` after `Find bar` reads `A search input…`.
pub(crate) fn after_name(text: &str, name: &str) -> String {
    text.get(..name.len())
        .filter(|head| head.eq_ignore_ascii_case(name))
        .and_then(|_| text[name.len()..].strip_prefix(": "))
        .and_then(capitalized)
        .unwrap_or_else(|| text.to_owned())
}

/// A showcase's tab label beside its siblings: its title without the subject's title it repeats
/// (`Chat panel, empty` under `Chat panel` reads `Empty`), `Default` when it is only that title.
pub(crate) fn variant_label(subject: &str, showcase: &str) -> String {
    if showcase == subject {
        return "Default".to_owned();
    }
    showcase
        .strip_prefix(subject)
        .and_then(|rest| rest.strip_prefix(", "))
        .and_then(capitalized)
        .unwrap_or_else(|| showcase.to_owned())
}

/// `text` with its first letter in upper case; `None` when it is empty.
fn capitalized(text: &str) -> Option<String> {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
}

#[cfg(test)]
mod tests {
    use super::{Item, Library, after_name, summary, variant_label};
    use gc_showcase::gpui_kit::{AnyView, App, Window};
    use gc_showcase::{Showcase, Subject};
    use gc_templates::TEMPLATES;

    fn unbuilt(_: &mut Window, _: &mut App) -> AnyView {
        unreachable!("the library never builds a showcase")
    }

    fn showcase(id: &'static str, subject: Subject) -> Showcase {
        Showcase {
            id,
            title: id,
            subject,
            size: (100, 100),
            source: "",
            build: unbuilt,
        }
    }

    #[test]
    fn summary_is_the_first_doc_paragraph_on_one_line() {
        let source = "//! Find bar: an input\n//! docked above content.\n//!\n//! # Use\nuse std;";
        assert_eq!(summary(source), "Find bar: an input docked above content.");
        assert_eq!(summary("use std;"), "");
    }

    #[test]
    fn every_registered_template_has_a_summary() {
        for template in TEMPLATES {
            assert!(!summary(template.source).is_empty(), "{}", template.id);
        }
    }

    #[test]
    fn summaries_drop_the_name_they_open_with() {
        assert_eq!(
            after_name("Find bar: a search input.", "Find bar"),
            "A search input."
        );
        assert_eq!(after_name("find bar: docked.", "Find bar"), "Docked.");
        assert_eq!(after_name("A find bar.", "Find bar"), "A find bar.");
        assert_eq!(after_name("Find bar:", "Find bar"), "Find bar:");
    }

    #[test]
    fn variant_labels_drop_the_repeated_subject() {
        assert_eq!(variant_label("Chat panel", "Chat panel"), "Default");
        assert_eq!(variant_label("Chat panel", "Chat panel, empty"), "Empty");
        assert_eq!(
            variant_label("Confirm dialog", "Confirm dialog, unsaved changes"),
            "Unsaved changes"
        );
        assert_eq!(
            variant_label("Button", "Button variants"),
            "Button variants"
        );
        assert_eq!(variant_label("Button", "Smoke"), "Smoke");
    }

    #[test]
    fn templates_lead_and_components_group_their_showcases() {
        let first = TEMPLATES[0].id;
        let library = Library::new(vec![
            showcase("a", Subject::Component("Button")),
            showcase("b", Subject::Template(first)),
            showcase("c", Subject::Component("Input")),
            showcase("d", Subject::Component("Button")),
            showcase("e", Subject::Template("not-a-template")),
        ]);
        assert_eq!(library.template_count(), TEMPLATES.len());
        assert_eq!(library.entries[0].showcases, [1]);
        let components: Vec<(&str, Vec<usize>)> = library.entries[TEMPLATES.len()..]
            .iter()
            .map(|entry| match entry.item {
                Item::Component(name) => (name, entry.showcases.clone()),
                Item::Template(template) => panic!("template {} after components", template.id),
            })
            .collect();
        assert_eq!(components, [("Button", vec![0, 3]), ("Input", vec![2])]);
        assert_eq!(library.showcase_index("d"), Some(3));
    }
}
