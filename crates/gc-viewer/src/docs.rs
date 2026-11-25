//! The Docs page: the guide of `gc_docs::DOCS`, one page at a time. A sidebar lists the pages,
//! the article column shows the page's title and Markdown drawn by the Kit's `TextView`, an
//! "On this page" outline beside it lists the page's sections, and links to the previous and
//! next page close it.
//!
//! The body is cut before every level-two heading (outside a code fence) and each part is one
//! `TextView`: the parts' positions in the scrolled column are what the outline scrolls to and
//! what marks the section being read. `TextView` reports no positions of its own blocks. Code
//! blocks get a copy button through `TextView::code_block_actions`, wide tables scroll inside
//! the column through the table style, and links are followed through
//! `TextView::on_link_click`: a guide page id (with an optional `#section`) within the Docs
//! page, an `https://` URL through the platform.

use std::cell::Cell;
use std::rc::Rc;

use gc_docs::{DOCS, Doc};
use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::clipboard::Clipboard;
use gc_showcase::gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gc_showcase::gpui_kit::component::text::{TextView, TextViewState, TextViewStyle};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::prelude::FluentBuilder as _;
use gc_showcase::gpui_kit::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FocusHandle, FontWeight,
    InteractiveElement as _, IntoElement, Overflow, ParentElement as _, Pixels, ScrollHandle,
    SharedString, Stateful, StatefulInteractiveElement as _, StyleRefinement, Styled as _, Window,
    canvas, div, point, px, relative, rems,
};

use crate::pages::{
    PAGE_PADDING, RING_ROOM, SIDEBAR_TAB_INDEX, arrow_keys, control_focus, sidebar_row,
};
use crate::{Page, Viewer};

/// The article column's width at most: about 75 characters of body text a line.
const ARTICLE_WIDTH: f32 = 720.;
const BODY_SIZE: f32 = 16.;
/// Line height of body text over its size.
const BODY_LEADING: f32 = 1.75;
const TITLE_SIZE: f32 = 40.;
/// Space above the title, and above the outline.
const ARTICLE_TOP: f32 = 56.;
/// Space between one section's last block and the next section's heading.
const SECTION_GAP: f32 = 44.;
/// Room at the top of a code block for its language and copy button.
const CODE_HEADER: f32 = 40.;
const OUTLINE_WIDTH: f32 = 216.;
/// Space between the article column and the outline.
const OUTLINE_GAP: f32 = 48.;
/// How far below the top of the visible column a heading still counts as the one being read.
const READING_LINE: f32 = 96.;
/// How far below the top of the visible column a heading lands when it is scrolled to.
const JUMP_MARGIN: f32 = 24.;

/// The Docs page's state: which page is shown, its scroll position, and the parsed parts of
/// every page shown so far, kept so a page comes back as it was left.
pub(crate) struct Guide {
    /// Index into `DOCS` of the page shown.
    page: usize,
    /// Per page of `DOCS`, its article once shown.
    articles: Vec<Option<Article>>,
    pub(crate) scroll: ScrollHandle,
    /// The section of the shown page to scroll to as soon as the page is laid out.
    jump: Rc<Cell<Option<usize>>>,
    /// Where the scrolled column's top was in the window in the last frame.
    column_top: Rc<Cell<Option<Pixels>>>,
}

impl Guide {
    pub(crate) fn new() -> Self {
        Self {
            page: 0,
            articles: DOCS.iter().map(|_| None).collect(),
            scroll: ScrollHandle::new(),
            jump: Rc::default(),
            column_top: Rc::default(),
        }
    }
}

/// One page cut into the parts `TextView` draws.
struct Article {
    /// The Markdown above the first section, when there is any.
    intro: Option<Part>,
    /// One per entry of `Doc::sections`, its heading first.
    sections: Vec<Part>,
}

struct Part {
    source: &'static str,
    state: Entity<TextViewState>,
    /// The top of the part's text (a section's heading) within the scrolled column, as of the
    /// last frame.
    top: Rc<Cell<Option<Pixels>>>,
}

impl Part {
    fn new(source: &'static str, cx: &mut App) -> Self {
        Self {
            source,
            state: cx.new(|cx| TextViewState::markdown(source, cx)),
            top: Rc::default(),
        }
    }

    /// Whether the view has parsed its Markdown: before, it draws nothing and its height is 0.
    fn parsed(state: &Entity<TextViewState>, source: &str, cx: &App) -> bool {
        state.read(cx).rendered_text().source().len() == source.len()
    }
}

/// `body` cut before every level-two heading outside a code fence: the part above the first
/// such heading (empty when the body starts with one), then one part per heading, which is one
/// per `Doc::sections` entry, in its order.
pub(crate) fn split(body: &str) -> (&str, Vec<&str>) {
    let mut cuts = Vec::new();
    let mut fenced = false;
    let mut at = 0;
    for line in body.split_inclusive('\n') {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        } else if !fenced && line.starts_with("## ") {
            cuts.push(at);
        }
        at += line.len();
    }
    let intro = &body[..cuts.first().copied().unwrap_or(body.len())];
    let sections = cuts
        .iter()
        .enumerate()
        .map(|(ix, &start)| &body[start..cuts.get(ix + 1).copied().unwrap_or(body.len())])
        .collect();
    (intro, sections)
}

/// The anchor a section title is linked by: lower case, words joined by `-`, punctuation
/// dropped, as `#build-the-tools` for "Build the tools".
pub(crate) fn slug(title: &str) -> String {
    let mut slug = String::new();
    for ch in title.chars() {
        if ch.is_alphanumeric() {
            slug.extend(ch.to_lowercase());
        } else if (ch == ' ' || ch == '-') && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    slug.trim_matches('-').to_owned()
}

/// Where a link of a guide page leads within the guide: `page-id` or `page-id#section`, the
/// section by its [`slug`] or its title; `None` for an unknown page.
pub(crate) fn resolve(target: &str) -> Option<(usize, Option<usize>)> {
    let (id, anchor) = match target.split_once('#') {
        Some((id, anchor)) => (id, Some(anchor)),
        None => (target, None),
    };
    let page = DOCS.iter().position(|doc| doc.id == id)?;
    let section = anchor.and_then(|anchor| {
        let anchor = anchor.to_lowercase();
        DOCS[page].sections().iter().position(|section| {
            slug(section.title) == anchor || section.title.to_lowercase() == anchor
        })
    });
    Some((page, section))
}

impl Viewer {
    /// Shows guide page `page` scrolled to its top, or to `section` once it is laid out.
    pub(crate) fn show_doc(
        &mut self,
        page: usize,
        section: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.go(Page::Docs, window, cx);
        if page != self.guide.page {
            self.settle_focus(window, cx);
        }
        if section.is_none() || page != self.guide.page {
            self.guide.scroll.set_offset(point(px(0.), px(0.)));
        }
        self.guide.page = page;
        self.guide.jump.set(section);
        cx.notify();
    }

    /// Follows a link of a guide page: an `https://` URL opens through the platform, a guide
    /// page id opens that page.
    fn follow(&mut self, target: &str, window: &mut Window, cx: &mut Context<Self>) {
        if target.starts_with("https://") {
            cx.open_url(target);
        } else if let Some((page, section)) = resolve(target) {
            self.show_doc(page, section, window, cx);
        }
    }

    /// The shown page's article, parsed when first shown.
    fn article(&mut self, cx: &mut App) -> &Article {
        let page = self.guide.page;
        self.guide.articles[page].get_or_insert_with(|| {
            let (intro, sections) = split(DOCS[page].body());
            Article {
                intro: (!intro.trim().is_empty()).then(|| Part::new(intro, cx)),
                sections: sections
                    .into_iter()
                    .map(|section| Part::new(section, cx))
                    .collect(),
            }
        })
    }

    /// The sidebar of the Docs page: every guide page by title, the shown one marked.
    pub(crate) fn docs_sidebar(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let focus: Rc<[FocusHandle]> = (0..DOCS.len())
            .map(|ix| control_focus(("doc-focus", ix), window, cx))
            .collect();
        let rows: Vec<AnyElement> = DOCS
            .iter()
            .enumerate()
            .map(|(ix, doc)| {
                let row = sidebar_row(("doc", ix), doc.title().into(), ix == self.guide.page, cx);
                self.control(
                    row,
                    focus[ix].clone(),
                    None,
                    window,
                    cx,
                    move |this, window, cx| this.show_doc(ix, None, window, cx),
                )
                .on_key_down(arrow_keys(focus.clone(), ix))
                .into_any_element()
            })
            .collect();
        v_flex()
            .track_focus(&self.sidebar_focus)
            .tab_group()
            .tab_index(SIDEBAR_TAB_INDEX)
            .flex_none()
            .w(px(crate::pages::SIDEBAR_WIDTH))
            .h_full()
            .px_3()
            .pt_6()
            .child(
                div()
                    .px_3()
                    .pb_2()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(muted)
                    .child("Guide"),
            )
            .child(
                div()
                    .id("doc-list")
                    .flex_1()
                    .min_h_0()
                    .mx(px(-RING_ROOM))
                    .mt(px(-RING_ROOM))
                    .px(px(RING_ROOM))
                    .pt(px(RING_ROOM))
                    .overflow_y_scroll()
                    .pb_6()
                    .children(rows),
            )
    }

    /// The Docs page in a main column `main` wide: the scrolled article, and the outline that
    /// stays beside it when there is room for one. `compact` puts a page menu above the title
    /// in place of the sidebar.
    pub(crate) fn docs_page(
        &mut self,
        main: Pixels,
        compact: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (AnyElement, Option<AnyElement>) {
        let page = self.guide.page;
        let doc = &DOCS[page];
        let sections = doc.sections();
        let with_outline = !sections.is_empty()
            && main >= px(ARTICLE_WIDTH + OUTLINE_GAP + OUTLINE_WIDTH + 2. * PAGE_PADDING);
        let style = text_style();
        let view = cx.entity().downgrade();
        let scroll = self.guide.scroll.clone();
        let column_top = self.guide.column_top.clone();
        let jump = self.guide.jump.clone();

        let article = self.article(cx);
        let part_view = |part: &Part| {
            let view = view.clone();
            TextView::new(&part.state)
                .selectable(true)
                .style(style.clone())
                .code_block_actions(|block, _, cx| {
                    let theme = cx.theme();
                    h_flex()
                        .gap_1p5()
                        .items_center()
                        .pl_2()
                        .children(block.lang().map(|lang| {
                            div()
                                .font_family(theme.font_family.clone())
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(lang)
                        }))
                        .child(
                            Clipboard::new("copy")
                                .value(block.code())
                                .tooltip("Copy code"),
                        )
                })
                .on_link_click(move |target, _, window, cx| {
                    let target = target.clone();
                    _ = view.update(cx, |this, cx| this.follow(&target, window, cx));
                })
        };
        // A part under the gap that sets it off from the one above, measured where its text
        // starts.
        let measured = |part: &Part, gap: bool| {
            let top = part.top.clone();
            let column_top = column_top.clone();
            div()
                .w_full()
                .when(gap, |part| part.pt(px(SECTION_GAP)))
                .child(
                    div()
                        .relative()
                        .w_full()
                        .child(
                            canvas(
                                move |bounds, _, _| {
                                    if let Some(column) = column_top.get() {
                                        top.set(Some(bounds.top() - column));
                                    }
                                },
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .size_full(),
                        )
                        .child(part_view(part)),
                )
        };
        let intro = article.intro.as_ref().map(|part| measured(part, false));
        let parts: Vec<Div> = article
            .sections
            .iter()
            .enumerate()
            .map(|(ix, part)| measured(part, ix > 0 || intro.is_some()))
            .collect();
        let tops: Vec<Rc<Cell<Option<Pixels>>>> = article
            .sections
            .iter()
            .map(|part| part.top.clone())
            .collect();
        let states: Vec<(Entity<TextViewState>, &'static str)> = article
            .intro
            .iter()
            .chain(&article.sections)
            .map(|part| (part.state.clone(), part.source))
            .collect();

        // Scrolls to the section asked for once every part has parsed and been laid out, so
        // its position is final: in the frame's prepaint, after every part has been measured.
        let settle = canvas(
            {
                let tops = tops.clone();
                let scroll = scroll.clone();
                move |_, window, cx| {
                    let Some(target) = jump.get() else { return };
                    let parsed = states
                        .iter()
                        .all(|(state, source)| Part::parsed(state, source, cx));
                    if let (true, Some(top)) = (parsed, tops.get(target).and_then(|top| top.get()))
                    {
                        let y = (top - px(JUMP_MARGIN)).max(px(0.));
                        scroll.set_offset(point(px(0.), -y));
                        jump.set(None);
                        window.request_animation_frame();
                    }
                }
            },
            |_, _, _, _| {},
        );

        let border = cx.theme().border;
        let neighbours = [
            (page.checked_sub(1), false),
            ((page + 1 < DOCS.len()).then_some(page + 1), true),
        ];
        let links: Vec<AnyElement> = neighbours
            .into_iter()
            .map(|(target, next)| match target {
                Some(ix) => {
                    let focus = control_focus(("doc-link-focus", usize::from(next)), window, cx);
                    let link = page_link(ix, next, cx);
                    let scroll = Some(&self.guide.scroll);
                    self.control(link, focus, scroll, window, cx, move |this, window, cx| {
                        this.show_doc(ix, None, window, cx)
                    })
                    .into_any_element()
                }
                None => div().flex_1().into_any_element(),
            })
            .collect();
        let foot = h_flex()
            .w_full()
            .gap_4()
            .mt(px(SECTION_GAP + 16.))
            .pt_8()
            .border_t_1()
            .border_color(border)
            .children(links);

        let column = v_flex()
            .w_full()
            .max_w(px(ARTICLE_WIDTH))
            .mx_auto()
            .text_size(px(BODY_SIZE))
            .line_height(relative(BODY_LEADING))
            .when(compact, |column| column.child(self.page_menu(cx)))
            .child(
                div()
                    .pb_6()
                    .text_size(px(TITLE_SIZE))
                    .line_height(relative(1.15))
                    .font_weight(FontWeight::BOLD)
                    .child(doc.title()),
            )
            .children(intro)
            .children(parts)
            .child(foot)
            .child(settle.size_0());

        let reserve = if with_outline {
            OUTLINE_GAP + OUTLINE_WIDTH
        } else {
            0.
        };
        let content = div()
            .relative()
            .w_full()
            .pl(px(PAGE_PADDING))
            .pr(px(PAGE_PADDING + reserve))
            .pt(px(ARTICLE_TOP))
            .pb_24()
            .child(
                canvas(
                    move |bounds, _, _| column_top.set(Some(bounds.top())),
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(column)
            .into_any_element();

        let outline = with_outline.then(|| {
            let current = self.reading(&tops);
            self.outline(doc, current, window, cx).into_any_element()
        });
        (content, outline)
    }

    /// The section being read: the last whose heading has passed the reading line, the last
    /// section once the column is scrolled to its end, the first before any has.
    fn reading(&self, tops: &[Rc<Cell<Option<Pixels>>>]) -> usize {
        let scroll = &self.guide.scroll;
        let scrolled = -scroll.offset().y;
        let end = scroll.max_offset().y;
        if end > px(0.) && scrolled >= end - px(1.) {
            return tops.len().saturating_sub(1);
        }
        tops.iter()
            .take_while(|top| {
                top.get()
                    .is_some_and(|top| top <= scrolled + px(READING_LINE))
            })
            .count()
            .saturating_sub(1)
    }

    /// "On this page": the page's sections, the one being read marked; a click scrolls the
    /// article to the section's heading.
    fn outline(
        &self,
        doc: &'static Doc,
        current: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = cx.theme().clone();
        let entries: Vec<AnyElement> = doc
            .sections()
            .into_iter()
            .enumerate()
            .map(|(ix, section)| {
                let active = ix == current;
                let entry = div()
                    .id(("outline", ix))
                    .relative()
                    .pl_4()
                    .py_1()
                    .cursor_pointer()
                    .text_color(if active {
                        theme.foreground
                    } else {
                        theme.muted_foreground
                    })
                    .when(active, |entry| {
                        entry.font_weight(FontWeight::MEDIUM).child(
                            div()
                                .absolute()
                                .left(px(-1.))
                                .top_0()
                                .bottom_0()
                                .w(px(2.))
                                .bg(theme.foreground),
                        )
                    })
                    .when(!active, |entry| {
                        entry.hover(|entry| entry.text_color(theme.foreground))
                    })
                    .child(section.title);
                let focus = control_focus(("outline-focus", ix), window, cx);
                self.control(entry, focus, None, window, cx, move |this, _, cx| {
                    this.guide.jump.set(Some(ix));
                    cx.notify();
                })
                .into_any_element()
            })
            .collect();
        // As tall as the main column, so a long outline scrolls instead of running off it.
        v_flex()
            .absolute()
            .top_0()
            .bottom_0()
            .right(px(PAGE_PADDING))
            .w(px(OUTLINE_WIDTH))
            .pt(px(ARTICLE_TOP))
            .pb_6()
            .gap_3()
            .text_sm()
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.muted_foreground)
                    .child("On this page"),
            )
            .child(
                div()
                    .id("outline")
                    .flex_1()
                    .min_h_0()
                    .m(px(-RING_ROOM))
                    .p(px(RING_ROOM))
                    .overflow_y_scroll()
                    .child(
                        v_flex()
                            .border_l_1()
                            .border_color(theme.border)
                            .children(entries),
                    ),
            )
    }

    /// In place of the sidebar on a narrow window: the shown page's title, opening the list of
    /// pages.
    fn page_menu(&self, cx: &mut Context<Self>) -> Div {
        let view = cx.entity();
        let current = self.guide.page;
        h_flex().pb_6().child(
            Button::new("doc-pages")
                .outline()
                .small()
                .icon(IconName::BookOpen)
                .label(DOCS[current].title())
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, _| {
                    DOCS.iter().enumerate().fold(menu, |menu, (ix, doc)| {
                        let view = view.clone();
                        menu.item(
                            PopupMenuItem::new(doc.title())
                                .checked(ix == current)
                                .on_click(move |_, window, cx| {
                                    view.update(cx, |this, cx| this.show_doc(ix, None, window, cx))
                                }),
                        )
                    })
                }),
        )
    }
}

/// The link to guide page `ix` at the foot of a page: the previous page on the left, the next
/// on the right.
fn page_link(ix: usize, next: bool, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let (label, icon): (SharedString, _) = if next {
        ("Next".into(), IconName::ChevronRight)
    } else {
        ("Previous".into(), IconName::ChevronLeft)
    };
    let border = theme.muted_foreground;
    v_flex()
        .id(("doc-link", ix))
        .flex_1()
        .min_w_0()
        .gap_1()
        .px_5()
        .py_4()
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .cursor_pointer()
        .hover(|link| link.border_color(border))
        .when(next, |link| link.items_end())
        .child(
            div()
                .text_sm()
                .line_height(relative(1.4))
                .text_color(theme.muted_foreground)
                .child(label),
        )
        .child(
            h_flex()
                .gap_1()
                .line_height(relative(1.4))
                .font_weight(FontWeight::MEDIUM)
                .when(!next, |title| title.child(Icon::new(icon.clone()).small()))
                .child(div().truncate().child(DOCS[ix].title()))
                .when(next, |title| title.child(Icon::new(icon).small())),
        )
}

/// How `TextView` draws a guide page beyond what the theme gives it: a wider paragraph gap,
/// headings well above the body size, room at the top of a code block for its language and
/// copy button, and tables that scroll inside the column once their columns cannot shrink.
fn text_style() -> TextViewStyle {
    let mut table = StyleRefinement::default();
    table.overflow.x = Some(Overflow::Scroll);
    TextViewStyle::default()
        .paragraph_gap(rems(1.))
        .heading_font_size(|level, _| {
            px(match level {
                1 => 32.,
                2 => 26.,
                3 => 20.,
                _ => 17.,
            })
        })
        .code_block(StyleRefinement::default().pt(px(CODE_HEADER)))
        .table(table)
        .table_cell(
            StyleRefinement::default()
                .text_size(px(14.))
                .line_height(relative(1.5)),
        )
}

#[cfg(test)]
mod tests {
    use super::{resolve, slug, split};

    #[test]
    fn the_body_is_cut_before_each_section_heading_outside_fences() {
        let body = "Intro.\n\n## One\n\nText.\n\n```md\n## Not\n```\n\n## Two\n\nEnd.\n";
        let (intro, sections) = split(body);
        assert_eq!(intro, "Intro.\n\n");
        assert_eq!(
            sections,
            [
                "## One\n\nText.\n\n```md\n## Not\n```\n\n",
                "## Two\n\nEnd.\n"
            ]
        );
        assert_eq!(split("## Only\n").0, "");
        assert_eq!(split("No sections.").1, Vec::<&str>::new());
    }

    #[test]
    fn every_page_has_a_part_per_section() {
        for doc in gc_docs::DOCS {
            let (intro, sections) = split(doc.body());
            assert_eq!(sections.len(), doc.sections().len(), "{}", doc.id);
            let joined: String = std::iter::once(intro).chain(sections).collect();
            assert_eq!(joined, doc.body(), "{}", doc.id);
        }
    }

    #[test]
    fn anchors_are_slugs_of_section_titles() {
        assert_eq!(slug("Build the tools"), "build-the-tools");
        assert_eq!(slug("Quick start with AI"), "quick-start-with-ai");
        assert_eq!(slug("What's new: 0.8"), "whats-new-08");
        let first = &gc_docs::DOCS[0];
        assert_eq!(resolve(first.id), Some((0, None)));
        if let Some(section) = first.sections().first() {
            let target = format!("{}#{}", first.id, slug(section.title));
            assert_eq!(resolve(&target), Some((0, Some(0))));
        }
        assert_eq!(resolve("no-such-page"), None);
    }
}
