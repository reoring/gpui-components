//! Inline diagrams for Markdown. Use [`render`] for a single document or [`Cache`] for
//! a host that splits Markdown into leaves and resolves its own file references.

use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::ops::Range;
use std::sync::Arc;

use gc_diagram::{Colors, DiagramBlock, DiagramKind};
use gc_diagram_model::markdown::collect;
use gpui_kit::base::text::TextView;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{
    App, AppContext as _, Context, ElementId, ImageSource, RenderImage, SharedString, SharedUri,
    Task, Window,
};

const URL: &str = "gc-diagram:image/";
const IMAGE_BUDGET: usize = 64 * 1024 * 1024;

type Source = (DiagramKind, Arc<str>);
type Rasters = Vec<Option<Arc<RenderImage>>>;

/// Render a Markdown document with the active Kit theme. Call during the view's render,
/// keeping `id` stable and unique within that view. The window retains the parsed blocks
/// and images across frames and redraws when background rendering completes. Unsupported
/// diagrams, Base queries and file embeds stay as source; this does not resolve files.
/// Pass a retained `SharedString` for long documents so unchanged frames compare by identity.
///
/// ```
/// use gc_markdown::diagrams;
/// use gpui_kit::{App, Window, base::text::TextView};
///
/// fn page(window: &mut Window, cx: &mut App) -> TextView {
///     let source = "# Route\n\n```mermaid\ngraph LR\n  A --> B\n```\n\n$$x^2$$";
///     diagrams::render("route", source, window, cx)
/// }
/// ```
pub fn render(
    id: impl Into<ElementId>,
    source: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) -> TextView {
    let id = id.into();
    let state = window.use_keyed_state(id.clone(), cx, |_, cx: &mut Context<Document>| {
        cx.on_release(|doc, cx| doc.cache.release_unused(cx))
            .detach();
        Document::default()
    });
    let colors = Colors::from(cx.theme());
    let doc = state.read(cx);
    let source = source.into();
    let edited = doc.source != source;
    if edited || doc.colors != Some(colors) {
        state.update(cx, |doc, cx| {
            if edited {
                doc.blocks = collect(&source);
                doc.source = source;
            }
            let reuse = doc.colors.replace(colors) == Some(colors);
            doc.cache.prepare(
                inline(&doc.blocks),
                colors,
                reuse,
                |doc| &mut doc.cache,
                Document::replace,
                cx,
            );
            doc.replace();
        });
    }
    let doc = state.read(cx);
    // The active Kit theme already installs its cached text style and highlighter.
    let text = TextView::markdown(id, doc.rendered.clone());
    #[cfg(feature = "syntax")]
    let text = {
        // Code colour changes need not invalidate a diagram or a Markdown parse.
        let palette = gc_syntax::Palette::from_theme(cx.theme());
        let mut syntax = doc.syntax.borrow_mut();
        if syntax
            .as_ref()
            .is_none_or(|(previous, _)| *previous != palette)
        {
            *syntax = Some((palette, super::text::syntax_highlighter(palette)));
        }
        text.shared_code_block_highlighter(syntax.as_ref().unwrap().1.clone())
    };
    if doc.has_images {
        doc.cache.with_images(text, |uri| uri.clone().into())
    } else {
        text
    }
}

#[derive(Default)]
struct Document {
    source: SharedString,
    blocks: Vec<DiagramBlock>,
    colors: Option<Colors>,
    cache: Cache,
    rendered: SharedString,
    has_images: bool,
    #[cfg(feature = "syntax")]
    syntax: std::cell::RefCell<Option<(gc_syntax::Palette, super::text::CodeHighlighter)>>,
}

impl Document {
    fn replace(&mut self) {
        self.rendered = match self.cache.markdown(0, &self.source).0 {
            Cow::Borrowed(_) => self.source.clone(),
            Cow::Owned(text) => text.into(),
        };
        self.has_images = shows_images(&self.rendered);
    }
}

fn inline(blocks: &[DiagramBlock]) -> impl Iterator<Item = (usize, &DiagramBlock, Arc<str>)> {
    blocks
        .iter()
        .filter(|block| block.kind != DiagramKind::Base && block.attachment().is_none())
        .map(|block| (0, block, block.source.clone()))
}

/// Whether a rendered leaf needs the diagram image resolver.
pub fn shows_images(source: &str) -> bool {
    source.contains(URL)
}

/// Retain one cache per document. Only a successful raster replaces the source. Replacements
/// preserve line numbers for links, task checkboxes and other source-relative actions.
#[derive(Default)]
pub struct Cache {
    placements: Vec<Placement>,
    /// Equal sources, including multiple embeds of the same file, share one slot. A failed
    /// source keeps its slot too, so it is not retried on each edit elsewhere in the note.
    slots: HashMap<Source, usize>,
    images: Arc<Rasters>,
    task: Option<Task<()>>,
}

struct Placement {
    leaf: usize,
    lines: Range<usize>,
    kind: DiagramKind,
    attachment: bool,
    slot: usize,
}

fn bytes(image: &RenderImage) -> usize {
    image.as_bytes(0).map_or(0, <[u8]>::len)
}

impl Cache {
    /// Whether the preceding document had any resolved placements.
    pub fn is_empty(&self) -> bool {
        self.placements.is_empty()
    }

    /// Install a new revision, cancelling any previous batch. Supply `(leaf, block, source)`
    /// in document order, with block lines relative to their leaf and sources already resolved
    /// by the host. Omit inaccessible blocks. Set `reuse` only for the same document and colours.
    ///
    /// `cache` locates this cache on the owning entity. Refresh the affected leaves immediately
    /// after calling this method; `changed` runs when new images are ready, before notifying
    /// the owning entity to draw again.
    pub fn prepare<'a, T: 'static>(
        &mut self,
        blocks: impl IntoIterator<Item = (usize, &'a DiagramBlock, Arc<str>)>,
        colors: Colors,
        reuse: bool,
        cache: fn(&mut T) -> &mut Self,
        changed: impl FnOnce(&mut T) + 'static,
        cx: &mut Context<T>,
    ) {
        // Dropping the task cancels the old batch. Unfinished slots must not become failures.
        let complete = self.task.take().is_none();
        let mut slots = HashMap::new();
        let mut pending = Vec::new();
        let mut images = Vec::new();
        let mut budget = IMAGE_BUDGET;
        self.placements.clear();
        for (leaf, block, source) in blocks {
            let entry = slots.entry((block.kind, source));
            let slot = *entry.or_insert_with_key(|source| {
                let slot = images.len();
                let previous = reuse.then(|| self.slots.remove(source)).flatten();
                let image = previous.and_then(|i| self.images[i].clone());
                if let Some(image) = &image {
                    budget = budget.saturating_sub(bytes(image));
                } else if previous.is_none() || !complete {
                    pending.push((slot, source.clone()));
                }
                images.push(image);
                slot
            });
            self.placements.push(Placement {
                leaf,
                lines: block.lines.clone(),
                kind: block.kind,
                attachment: block.attachment().is_some(),
                slot,
            });
        }
        self.release_unused(cx);
        self.slots = slots;
        self.images = Arc::new(images);
        if pending.is_empty() {
            return;
        }
        let renderer = cx.svg_renderer();
        // Every revision has its own allocation, even when reverting to a previous source.
        let revision = Arc::downgrade(&self.images);
        self.task = Some(cx.spawn(async move |this, cx| {
            let mut ready = Vec::new();
            let mut over_budget = Vec::new();
            for (slot, (kind, source)) in pending {
                // Await one raster at a time so an edit or a theme switch can cancel the rest.
                let renderer = renderer.clone();
                let (source, image) = cx
                    .background_spawn(async move {
                        let image = gc_diagram::render(kind, &source, colors, &renderer);
                        (source, image)
                    })
                    .await;
                if let Some(image) = image {
                    let size = bytes(&image);
                    if size <= budget {
                        budget -= size;
                        ready.push((slot, image));
                    } else {
                        // Lack of space is not a parse failure. Try again after an edit
                        // that may have removed another large picture.
                        over_budget.push((kind, source));
                    }
                }
            }
            this.update(cx, |view, cx| {
                let cache = cache(view);
                if revision.as_ptr() != Arc::as_ptr(&cache.images) {
                    return;
                }
                drop(revision);
                cache.task.take();
                for source in over_budget {
                    cache.slots.remove(&source);
                }
                if !ready.is_empty() {
                    let images = Arc::make_mut(&mut cache.images);
                    for (slot, image) in ready {
                        images[slot] = Some(image);
                    }
                    changed(view);
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    // A draw borrows its window out of App; release stale atlas entries after that draw.
    fn release_unused(&mut self, cx: &mut App) {
        if !self.slots.is_empty() {
            let old = std::mem::take(&mut self.slots);
            let rasters = self.images.clone();
            cx.defer(move |cx| {
                for slot in old.into_values() {
                    if let Some(image) = &rasters[slot] {
                        cx.drop_image(image.clone(), None);
                    }
                }
            });
        }
    }

    /// Decorate one leaf. The flag identifies a rendered attachment-link leaf whose
    /// destination must not be rewritten again by the host.
    pub fn markdown<'a>(&self, leaf: usize, text: &'a str) -> (Cow<'a, str>, bool) {
        let first = self.placements.partition_point(|p| p.leaf < leaf);
        let Some(p) = self.placements.get(first).filter(|p| p.leaf == leaf) else {
            return (Cow::Borrowed(text), false);
        };
        let attachment = p.attachment && self.images[p.slot].is_some();
        let placements = self.placements[first..]
            .iter()
            .take_while(|p| p.leaf == leaf);
        let markdown = replace(
            text,
            placements.map(|p| {
                let image = self.images[p.slot]
                    .as_ref()
                    .map(|image| (image.id.0, f32::from(gc_diagram::display_size(image).width)));
                (p, image)
            }),
        );
        (markdown, attachment)
    }

    /// Resolve generated images and delegate other URIs to the host. Never retain old
    /// rasters in dormant text views. Include GPUI's unique image id so an old parsed
    /// tree cannot display a new image occupying the same slot.
    pub fn with_images(
        &self,
        text: TextView,
        fallback: impl Fn(&SharedUri) -> ImageSource + Send + Sync + 'static,
    ) -> TextView {
        let images = Arc::downgrade(&self.images);
        text.image_source(move |uri| {
            let url: &str = uri.as_ref();
            if let Some(key) = url.strip_prefix(URL)
                && let Some((slot, id)) = key.split_once('/')
                && let (Ok(slot), Ok(id)) = (slot.parse::<usize>(), id.parse::<usize>())
                && let Some(images) = images.upgrade()
                && let Some(Some(image)) = images.get(slot)
                && image.id.0 == id
            {
                ImageSource::Render(image.clone())
            } else {
                fallback(uri)
            }
        })
    }
}

/// Replace complete blocks only. Blank a fence's outer lines to keep adjacent prose out of
/// the image paragraph. Raw SVG must never be interpreted as HTML, even on failure.
fn replace<'a, 'p>(
    text: &'a str,
    placements: impl Iterator<Item = (&'p Placement, Option<(usize, f32)>)>,
) -> Cow<'a, str> {
    let mut out = String::new();
    let mut lines = text.split_inclusive('\n');
    let (mut line, mut offset, mut copied) = (0, 0, 0);
    for (p, image) in placements {
        if p.lines.is_empty() || p.lines.start < line {
            continue;
        }
        for part in lines.by_ref().take(p.lines.start - line) {
            offset += part.len();
        }
        let start = offset;
        line = p.lines.start;
        for part in lines.by_ref().take(p.lines.len()) {
            offset += part.len();
            line += 1;
        }
        if line != p.lines.end {
            break;
        }
        let end = offset - usize::from(text.as_bytes()[offset - 1] == b'\n');
        let block = &text[start..end];
        if let Some((id, width)) = image {
            out.push_str(&text[copied..start]);
            let before = usize::from(p.lines.len() >= 3);
            if before > 0 {
                out.push('\n');
            }
            // An attachment has an independently resolved link as its entire leaf. Keep
            // its destination so the picture still opens the document on click.
            let link = p
                .attachment
                .then(|| block.rsplit_once("]("))
                .flatten()
                .and_then(|(_, tail)| tail.strip_suffix(')'));
            if let Some(url) = link {
                let _ = write!(out, "[![{:?}]({URL}{}/{id})]({url})", p.kind, p.slot);
            } else if p.lines.len() == 1
                && !text[offset..].is_empty()
                && !text[offset..].starts_with('\n')
            {
                // A stand-alone HTML tag would swallow the following Markdown up to a
                // blank line; a single-line equation has no spare line to separate it.
                let _ = write!(out, "![{:?}]({URL}{}/{id})", p.kind, p.slot);
            } else {
                let _ = write!(
                    out,
                    r#"<img src="{URL}{}/{id}" alt="{:?}" width="{width}" />"#,
                    p.slot, p.kind
                );
            }
            out.extend(std::iter::repeat_n('\n', p.lines.len() - 1 - before));
        } else if p.kind == DiagramKind::Svg && block.trim_start().starts_with('<') {
            out.push_str(&text[copied..start]);
            for ch in block.chars() {
                match ch {
                    // Backslashes alone don't protect against a raw HTML scanner.
                    '<' => out.push_str("&lt;"),
                    '>' => out.push_str("&gt;"),
                    '&' => out.push_str("&amp;"),
                    c if c.is_ascii_punctuation() => {
                        out.push('\\');
                        out.push(c);
                    }
                    c => out.push(c),
                }
            }
        } else {
            continue;
        }
        copied = end;
    }
    if copied == 0 {
        return Cow::Borrowed(text);
    }
    out.push_str(&text[copied..]);
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::{Cache, Colors, DiagramKind, Placement, URL, collect, inline, replace};
    use gpui_kit::{AppContext as _, TestAppContext, component::Theme};
    use std::borrow::Cow;

    #[gpui_kit::test]
    fn editing_mid_batch_renders_the_new_order_and_retries_unfinished_blocks(
        cx: &mut TestAppContext,
    ) {
        let cache = cx.new(|_| Cache::default());
        let first = r#"<svg width="12" height="10"><rect width="12" height="10"/></svg>"#;
        let second = r#"<svg width="26" height="10"><rect width="26" height="10"/></svg>"#;
        let edited = format!("{second}\n\n{first}\n\nAfter");
        let colors = Colors::from(&Theme::default());
        let prepare = |text: &str, cx: &mut TestAppContext| {
            let blocks = collect(text);
            cache.update(cx, |cache, cx| {
                cache.prepare(inline(&blocks), colors, true, |cache| cache, |_| {}, cx);
            });
        };
        prepare(first, cx);
        prepare(&edited, cx);
        cx.run_until_parked();
        let rendered = cx.read_entity(&cache, |cache, _| cache.markdown(0, &edited).0.into_owned());
        let lines: Vec<_> = rendered.lines().collect();
        assert!(lines[0].contains(r#"width="26""#), "{rendered}");
        assert!(lines[2].contains(r#"width="12""#), "{rendered}");
        assert_eq!(lines[4], "After");

        // Editing only prose must not flash the source or replace the images.
        let next = format!("{edited} an edit");
        prepare(&next, cx);
        cx.read_entity(&cache, |cache, _| {
            assert_eq!(cache.markdown(0, &next).0, format!("{rendered} an edit"));
        });
    }

    #[test]
    fn only_successful_diagrams_replace_source_without_moving_following_tasks() {
        let text = "前\n```mermaid\ngraph LR\n A-->B\n```\n後\n\n```svg\n<bad/>\n```\n\n$$x^2$$\n\n- [ ] task";
        let placements: Vec<_> = collect(text)
            .into_iter()
            .enumerate()
            .map(|(slot, block)| Placement {
                leaf: 0,
                lines: block.lines,
                kind: block.kind,
                attachment: false,
                slot,
            })
            .collect();
        let converted = replace(
            text,
            placements
                .iter()
                .map(|p| (p, (p.kind != DiagramKind::Svg).then_some((42, 120.)))),
        );
        assert_eq!(converted.matches(URL).count(), 2);
        assert!(converted.starts_with("前\n\n<img "));
        assert!(!converted.contains("A-->B"));
        assert!(!converted.contains("$$x^2$$"));
        assert!(converted.contains("後\n\n```svg\n<bad/>\n```"));
        assert_eq!(
            converted.lines().position(|s| s == "- [ ] task"),
            text.lines().position(|s| s == "- [ ] task")
        );
        assert!(matches!(
            replace(text, placements.iter().map(|p| (p, None))),
            Cow::Borrowed(_)
        ));
    }

    #[test]
    fn raw_svg_is_literal_until_accepted_and_never_loads_nested_images() {
        let svg = "<svg><image href=\"bad\"/><script>run()</script></svg>";
        let p = Placement {
            leaf: 0,
            lines: 0..1,
            kind: DiagramKind::Svg,
            attachment: false,
            slot: 0,
        };
        let failed = replace(svg, std::iter::once((&p, None)));
        assert!(!failed.contains("<image"));
        assert!(!failed.contains("<script"));
        assert_eq!(
            failed
                .replace('\\', "")
                .replace("&lt;", "<")
                .replace("&gt;", ">"),
            svg
        );
        let rendered = replace(svg, std::iter::once((&p, Some((31, 43.5)))));
        assert_eq!(
            rendered,
            r#"<img src="gc-diagram:image/0/31" alt="Svg" width="43.5" />"#
        );
    }

    #[test]
    fn standalone_keeps_unresolved_embeds_queries_and_prose_after_inline_math() {
        let text = "![[Map.canvas]]\n\n```base\nviews: []\n```\n\n$$x$$\nafter\n\n- [ ] task";
        let blocks = collect(text);
        let mut placements = inline(&blocks);
        let (leaf, block, source) = placements.next().unwrap();
        assert_eq!(&*source, "x");
        assert!(placements.next().is_none());
        let p = Placement {
            leaf,
            lines: block.lines.clone(),
            kind: block.kind,
            attachment: false,
            slot: 0,
        };
        let rendered = replace(text, std::iter::once((&p, Some((31, 43.5)))));
        assert_eq!(
            rendered,
            "![[Map.canvas]]\n\n```base\nviews: []\n```\n\n![Math](gc-diagram:image/0/31)\nafter\n\n- [ ] task"
        );
    }

    #[test]
    fn rendered_visual_embed_keeps_its_open_link_and_invalid_embed_stays_a_link() {
        let link = "[file](host://file/a%20b.canvas)";
        let p = Placement {
            leaf: 1,
            lines: 0..1,
            kind: DiagramKind::Canvas,
            attachment: true,
            slot: 4,
        };
        assert_eq!(replace(link, std::iter::once((&p, None))), link);
        assert_eq!(
            replace(link, std::iter::once((&p, Some((12, 200.))))),
            "[![Canvas](gc-diagram:image/4/12)](host://file/a%20b.canvas)"
        );
    }
}
