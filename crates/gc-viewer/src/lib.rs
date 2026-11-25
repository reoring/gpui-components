//! The viewer: one window, laid out as the library's website, that lists the templates and the
//! component showcases and shows each one live, so it can be clicked and typed into.
//!
//! Every page has a top bar: the product name, the `Components` and `Templates` pages, the
//! light/dark switch and the Kit version. The Components page has a sidebar that lists every
//! component (a search field narrows it) and a grid of cards by category; the Templates page has
//! a grid of cards that category pills filter. A card shows a pre-rendered preview of the entry's
//! first showcase (see [`Thumbnails`]); clicking a card or a sidebar row opens the entry's detail
//! page, which mounts its showcases live. Going back returns to the grid where it was scrolled.
//!
//! # Host
//!
//! A host performs the host duties of `gc-showcase` for its one window (init the Kit, select the
//! theme mode, open the window, wrap the root view in the Kit's `Root`) with [`Viewer`] as the
//! view inside `Root`, and tells it where the card previews are. The viewer then mounts
//! showcases inside itself: in an example panel at the showcase's size instead of a window.
//!
//! An overlay showcase keeps its own behaviour: the command palette covers its example panel,
//! and a dialog opened through the Kit's `Root` covers the whole window until it is answered. A
//! dialog still open when the page changes is closed with the showcase that opened it.

mod detail;
mod library;
mod pages;
mod thumbnail;

use std::rc::Rc;

use gc_showcase::Registry;
use gc_showcase::gpui_kit::component::input::{InputEvent, InputState};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gc_showcase::gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, Render, ScrollHandle, Subscription, Window,
    point, px,
};

use detail::{Detail, DetailEvent};
use library::Library;
pub use thumbnail::Thumbnails;

/// Where a host gets the component categories from: category title → catalog component names,
/// in display order, as `gc_gallery::component_categories` answers.
pub type Categories = fn() -> Vec<(&'static str, Vec<&'static str>)>;

/// The page the window shows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Components,
    Templates,
    /// One entry, by index into `Library::entries`.
    Detail(usize),
}

pub struct Viewer {
    library: Rc<Library>,
    thumbnails: Thumbnails,
    page: Page,
    /// The selected template category pill; `None` is All.
    template_filter: Option<&'static str>,
    search: Entity<InputState>,
    /// The sidebar search, trimmed and in lower case.
    query: String,
    detail: Entity<Detail>,
    components_scroll: ScrollHandle,
    templates_scroll: ScrollHandle,
    detail_scroll: ScrollHandle,
    sidebar_scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl Viewer {
    /// Lists `registry`'s showcases under the templates of `gc_templates::TEMPLATES` and the
    /// components they show, grouped by `categories`, with card previews from `thumbnails`, and
    /// opens on the Components page.
    pub fn new(
        registry: Registry,
        categories: Categories,
        thumbnails: Thumbnails,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let library = Rc::new(Library::new(registry(), categories()));
        let detail = cx.new(|_| Detail::new(library.clone()));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search components"));
        let subscriptions = vec![
            cx.subscribe_in(
                &detail,
                window,
                |this, _, event: &DetailEvent, window, cx| match event {
                    DetailEvent::Back => this.back(window, cx),
                },
            ),
            cx.subscribe_in(
                &search,
                window,
                |this, search, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => {
                        this.query = search.read(cx).value().trim().to_lowercase();
                        this.sidebar_scroll.set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => {
                        if let Some(&entry) = this.matching_components().first() {
                            this.open(entry, window, cx);
                        }
                    }
                    InputEvent::Focus | InputEvent::Blur => {}
                },
            ),
        ];
        Self {
            library,
            thumbnails,
            page: Page::Components,
            template_filter: None,
            search,
            query: String::new(),
            detail,
            components_scroll: ScrollHandle::new(),
            templates_scroll: ScrollHandle::new(),
            detail_scroll: ScrollHandle::new(),
            sidebar_scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    /// Opens `entry`'s detail page with its first showcase mounted.
    fn open(&mut self, entry: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.page = Page::Detail(entry);
        self.detail_scroll.set_offset(point(px(0.), px(0.)));
        self.detail
            .update(cx, |detail, cx| detail.show(entry, window, cx));
        cx.notify();
    }

    /// Shows a grid page; leaving a detail page unmounts its showcase.
    fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(self.page, Page::Detail(_)) {
            self.detail
                .update(cx, |detail, cx| detail.clear(window, cx));
        }
        self.page = page;
        cx.notify();
    }

    /// From a detail page, the grid its entry is on, scrolled where it was left.
    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = match self.page {
            Page::Detail(entry) if self.library.entries[entry].is_template() => Page::Templates,
            Page::Detail(_) | Page::Components => Page::Components,
            Page::Templates => Page::Templates,
        };
        self.go(page, window, cx);
    }

    fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        let mode = if cx.theme().is_dark() {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        Theme::change(mode, None, cx);
        cx.notify();
    }

    /// The component entries the sidebar lists: all of them by title, or those whose title
    /// contains the search.
    fn matching_components(&self) -> Vec<usize> {
        self.library
            .components_by_title
            .iter()
            .copied()
            .filter(|&entry| {
                self.query.is_empty()
                    || self.library.entries[entry]
                        .title()
                        .to_lowercase()
                        .contains(&self.query)
            })
            .collect()
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_site(window, cx)
    }
}

/// The window title hosts give the viewer's window.
pub const TITLE: &str = "gpui-components";
