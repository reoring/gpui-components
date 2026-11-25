//! The guide registry.
//!
//! A guide page is one Markdown file of the repository, `docs/guide/NN-<id>.md`: `NN` orders the
//! pages, `<id>` names the page, and the first line is its title as a level-one heading. The
//! build script registers whatever is in that directory, so adding a page changes no other file.
//! The crate has no dependency: the viewer draws the pages, and nothing else needs to.
//!
//! Pages are written for a reader of the site: they refer to repository files by path, not by
//! link, and link only to other guide pages, as `[Themes](themes)` with the page id as target.

/// One guide page.
pub struct Doc {
    /// Kebab-case, unique: the file name without its order prefix, e.g. `getting-started`.
    pub id: &'static str,
    /// The page's Markdown, title heading included.
    pub source: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/docs.rs"));

/// A section of a page: a level-two heading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub title: &'static str,
}

impl Doc {
    /// The text of the page's first line, a level-one heading.
    pub fn title(&self) -> &'static str {
        let first = self.source.lines().next().unwrap_or_default();
        first.strip_prefix("# ").unwrap_or(self.id).trim()
    }

    /// The page without its title heading: what is drawn under the title.
    pub fn body(&self) -> &'static str {
        match self.source.split_once('\n') {
            Some((first, rest)) if first.starts_with("# ") => rest.trim_start_matches('\n'),
            _ => self.source,
        }
    }

    /// The page's level-two headings in order, for an "on this page" outline. Headings inside
    /// fenced code blocks are not sections.
    pub fn sections(&self) -> Vec<Section> {
        let mut fenced = false;
        let mut sections = Vec::new();
        for line in self.source.lines() {
            if line.trim_start().starts_with("```") {
                fenced = !fenced;
            } else if !fenced && let Some(title) = line.strip_prefix("## ") {
                sections.push(Section {
                    title: title.trim(),
                });
            }
        }
        sections
    }
}

#[cfg(test)]
mod tests {
    use super::{DOCS, Doc};

    #[test]
    fn every_page_starts_with_its_title_and_ids_are_unique() {
        let mut ids: Vec<&str> = DOCS.iter().map(|doc| doc.id).collect();
        for doc in DOCS {
            assert!(
                doc.source.starts_with("# "),
                "{}: the first line must be `# Title`",
                doc.id
            );
            assert!(!doc.title().is_empty(), "{}", doc.id);
        }
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), DOCS.len());
        assert_eq!(DOCS.first().map(|doc| doc.id), Some("getting-started"));
    }

    #[test]
    fn links_point_at_guide_pages_or_the_web() {
        for doc in DOCS {
            let mut fenced = false;
            for line in doc.source.lines() {
                if line.trim_start().starts_with("```") {
                    fenced = !fenced;
                }
                if fenced {
                    continue;
                }
                for (at, _) in line.match_indices("](") {
                    let target = line[at + 2..].split(')').next().unwrap_or_default();
                    let page = target.split('#').next().unwrap_or_default();
                    assert!(
                        target.starts_with("https://") || DOCS.iter().any(|other| other.id == page),
                        "{}: link target `{target}` is neither a guide page nor an https URL",
                        doc.id
                    );
                }
            }
        }
    }

    #[test]
    fn headings_inside_code_fences_are_not_sections() {
        let doc = Doc {
            id: "x",
            source: "# T\n\n## One\n\n```md\n## Not\n```\n\n## Two\n",
        };
        let titles: Vec<&str> = doc.sections().iter().map(|section| section.title).collect();
        assert_eq!(titles, ["One", "Two"]);
        assert_eq!(doc.body(), "## One\n\n```md\n## Not\n```\n\n## Two\n");
    }
}
