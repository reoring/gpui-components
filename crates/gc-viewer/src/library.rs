//! What the viewer lists: the templates in registry order, then the components the showcases are
//! about in the order they first appear, each with the showcases whose subject it is, and the
//! categories both are browsed by.

use gc_contract::TemplateKind;
use gc_showcase::{Showcase, Subject};
use gc_templates::{CATEGORIES, TEMPLATES, Template};

/// Section of the components no category names.
pub(crate) const UNCATEGORISED: &str = "Other";

/// The subject of one entry.
pub(crate) enum Item {
    Template(&'static Template),
    /// A Kit component, by its catalog name.
    Component(&'static str),
}

pub(crate) struct Entry {
    pub item: Item,
    /// A template's own category, or the component category that lists the component.
    pub category: &'static str,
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

    /// The category, unless it only repeats the kind (an overlay in `Overlay`).
    pub fn distinct_category(&self) -> Option<&'static str> {
        (!self.category.eq_ignore_ascii_case(self.kind())).then_some(self.category)
    }

    /// The kind as a label: `Page`, `Overlay`, `Block`, `Component`.
    pub fn kind_title(&self) -> String {
        capitalized(self.kind()).unwrap_or_default()
    }

    /// Kind and category as a card's second line: `Page · Settings`, or `Overlay` alone.
    pub fn kind_line(&self) -> String {
        let kind = self.kind_title();
        match self.distinct_category() {
            Some(category) => format!("{kind} · {category}"),
            None => kind,
        }
    }

    /// One sentence about the subject: a template's first documentation paragraph, without the
    /// template's name it opens with, since the title stands right above it.
    pub fn summary(&self) -> String {
        match self.item {
            Item::Template(template) => after_name(&summary(template.source), template.title),
            Item::Component(_) => {
                "A GPUI Kit component, used as the Kit ships it; its examples show its variants \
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

/// A titled group of entries, in display order.
pub(crate) struct Section {
    pub title: &'static str,
    /// Indices into [`Library::entries`].
    pub entries: Vec<usize>,
}

/// The registry's showcases, the entries that group them, and how the entries are browsed.
pub(crate) struct Library {
    pub showcases: Vec<Showcase>,
    /// Templates first, then components.
    pub entries: Vec<Entry>,
    /// The components by category, in the order the categories list them; a component no
    /// category names closes the list under [`UNCATEGORISED`].
    pub component_sections: Vec<Section>,
    /// Every component entry, ordered by title regardless of letter case.
    pub components_by_title: Vec<usize>,
    /// The template categories that have a template, in `gc_templates::CATEGORIES` order.
    pub template_categories: Vec<&'static str>,
    /// The showcases the Themes page mounts live, as indices into [`Library::showcases`], in
    /// the order the host lists them.
    pub board: Vec<usize>,
}

impl Library {
    /// `categories` is category title → component names, as `gc_gallery::component_categories`
    /// answers; `board` is showcase ids, as `gc_gallery::theme_board` answers. A showcase whose
    /// template is not in `TEMPLATES` belongs to no entry; a category name without a showcase is
    /// skipped. The board skips an unknown id and an overlay template's showcase, which would
    /// cover the whole window instead of its own place on the board.
    pub fn new(
        showcases: Vec<Showcase>,
        categories: Vec<(&'static str, Vec<&'static str>)>,
        board: Vec<&'static str>,
    ) -> Self {
        let mut entries: Vec<Entry> = TEMPLATES
            .iter()
            .map(|template| Entry {
                item: Item::Template(template),
                category: template.category,
                showcases: (0..showcases.len())
                    .filter(|&ix| showcases[ix].subject == Subject::Template(template.id))
                    .collect(),
            })
            .collect();
        let category_of = |name: &str| {
            categories
                .iter()
                .find(|(_, names)| names.contains(&name))
                .map_or(UNCATEGORISED, |(title, _)| *title)
        };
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
                    category: category_of(name),
                    showcases: vec![ix],
                }),
            }
        }

        let component_entry = |name: &str| {
            entries
                .iter()
                .position(|entry| matches!(entry.item, Item::Component(other) if other == name))
        };
        let mut component_sections: Vec<Section> = categories
            .iter()
            .map(|(title, names)| Section {
                title,
                entries: names
                    .iter()
                    .filter_map(|name| component_entry(name))
                    .collect(),
            })
            .filter(|section| !section.entries.is_empty())
            .collect();
        let uncategorised: Vec<usize> = (0..entries.len())
            .filter(|&ix| !entries[ix].is_template() && entries[ix].category == UNCATEGORISED)
            .collect();
        if !uncategorised.is_empty() {
            component_sections.push(Section {
                title: UNCATEGORISED,
                entries: uncategorised,
            });
        }

        let mut components_by_title: Vec<usize> = (0..entries.len())
            .filter(|&ix| !entries[ix].is_template())
            .collect();
        components_by_title.sort_by_cached_key(|&ix| entries[ix].title().to_lowercase());
        let template_categories = CATEGORIES
            .iter()
            .copied()
            .filter(|category| {
                entries
                    .iter()
                    .any(|entry| entry.is_template() && entry.category == *category)
            })
            .collect();
        let board = board
            .into_iter()
            .filter_map(|id| showcases.iter().position(|showcase| showcase.id == id))
            .filter(|&ix| match showcases[ix].subject {
                Subject::Template(id) => TEMPLATES
                    .iter()
                    .find(|template| template.id == id)
                    .is_none_or(|template| !matches!(template.kind, TemplateKind::Overlay)),
                Subject::Component(_) => true,
            })
            .collect();

        Self {
            showcases,
            entries,
            component_sections,
            components_by_title,
            template_categories,
            board,
        }
    }

    /// The entry whose detail page shows showcase `ix`.
    pub fn entry_of(&self, ix: usize) -> Option<usize> {
        self.entries
            .iter()
            .position(|entry| entry.showcases.contains(&ix))
    }

    /// The showcase a card of `entry` previews: its first.
    pub fn cover(&self, entry: usize) -> Option<&Showcase> {
        self.entries[entry]
            .showcases
            .first()
            .map(|&ix| &self.showcases[ix])
    }

    pub fn template_entries(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.entries.len()).filter(|&ix| self.entries[ix].is_template())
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
    use super::{Item, Library, UNCATEGORISED, after_name, summary, variant_label};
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
        let library = Library::new(
            vec![
                showcase("a", Subject::Component("Button")),
                showcase("b", Subject::Template(first)),
                showcase("c", Subject::Component("Input")),
                showcase("d", Subject::Component("Button")),
                showcase("e", Subject::Template("not-a-template")),
            ],
            Vec::new(),
            Vec::new(),
        );
        assert_eq!(library.template_entries().count(), TEMPLATES.len());
        assert_eq!(library.entries[0].showcases, [1]);
        let components: Vec<(&str, Vec<usize>)> = library.entries[TEMPLATES.len()..]
            .iter()
            .map(|entry| match entry.item {
                Item::Component(name) => (name, entry.showcases.clone()),
                Item::Template(template) => panic!("template {} after components", template.id),
            })
            .collect();
        assert_eq!(components, [("Button", vec![0, 3]), ("Input", vec![2])]);
        assert_eq!(
            library.cover(TEMPLATES.len()).map(|cover| cover.id),
            Some("a")
        );
    }

    #[test]
    fn components_are_sectioned_by_category_and_listed_by_title() {
        let library = Library::new(
            vec![
                showcase("a", Subject::Component("Switch")),
                showcase("b", Subject::Component("alert")),
                showcase("c", Subject::Component("Button")),
                showcase("d", Subject::Component("Orphan")),
            ],
            vec![
                ("Action", vec!["Button", "NotShowcased"]),
                ("Empty", vec!["NotShowcased"]),
                ("Selection", vec!["Switch", "alert"]),
            ],
            Vec::new(),
        );
        let title = |entry: usize| library.entries[entry].title();
        let sections: Vec<(&str, Vec<&str>)> = library
            .component_sections
            .iter()
            .map(|section| {
                (
                    section.title,
                    section.entries.iter().map(|&e| title(e)).collect(),
                )
            })
            .collect();
        assert_eq!(
            sections,
            [
                ("Action", vec!["Button"]),
                ("Selection", vec!["Switch", "alert"]),
                (UNCATEGORISED, vec!["Orphan"]),
            ]
        );
        let by_title: Vec<&str> = library
            .components_by_title
            .iter()
            .map(|&e| title(e))
            .collect();
        assert_eq!(by_title, ["alert", "Button", "Orphan", "Switch"]);
        let switch = library.components_by_title[3];
        assert_eq!(library.entries[switch].category, "Selection");
    }

    #[test]
    fn the_kind_line_does_not_repeat_the_kind() {
        let library = Library::new(
            vec![showcase("a", Subject::Component("Button"))],
            vec![("Action", vec!["Button"])],
            Vec::new(),
        );
        let line = |id: &str| {
            let entry = library
                .entries
                .iter()
                .find(|entry| match entry.item {
                    Item::Template(template) => template.id == id,
                    Item::Component(name) => name == id,
                })
                .unwrap();
            entry.kind_line()
        };
        assert_eq!(line("settings-page"), "Page · Settings");
        assert_eq!(line("command-palette"), "Overlay");
        assert_eq!(line("Button"), "Component · Action");
    }

    #[test]
    fn template_categories_follow_the_vocabulary_order() {
        let library = Library::new(Vec::new(), Vec::new(), Vec::new());
        let expected: Vec<&str> = gc_templates::CATEGORIES.to_vec();
        assert_eq!(library.template_categories, expected);
        for entry in library.template_entries() {
            assert!(expected.contains(&library.entries[entry].category));
        }
    }

    #[test]
    fn the_board_keeps_the_host_order_without_unknown_ids_or_overlays() {
        let library = Library::new(
            vec![
                showcase("buttons", Subject::Component("Button")),
                showcase("palette", Subject::Template("command-palette")),
                showcase("settings", Subject::Template("settings-page")),
            ],
            Vec::new(),
            vec!["settings", "missing", "palette", "buttons"],
        );
        assert_eq!(library.board, [2, 0]);
        let settings = library.entry_of(2).unwrap();
        assert_eq!(library.entries[settings].title(), "Settings page");
    }
}
