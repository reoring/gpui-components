//! The viewer: one window, laid out as the library's website, that lists the templates, the
//! component showcases and the themes, and shows each one live, so it can be clicked and typed
//! into, beside the guide.
//!
//! Every page has a top bar: the product name, the `Docs`, `Components`, `Templates` and
//! `Themes` pages, the Kit version, the theme menu and the light/dark switch. The Docs page
//! shows the guide of `gc_docs::DOCS` one page at a time, with a sidebar of its pages and an
//! outline of the page's sections. The Components page has a sidebar
//! that lists every component (a search field narrows it) and a grid of cards by category; the
//! Templates page has a grid of cards that category pills filter. A card shows a pre-rendered
//! preview of the entry's first showcase in the current theme and mode (see [`Thumbnails`]);
//! clicking a card or a sidebar row opens the entry's detail page, which mounts its showcases
//! live. Going back returns to the grid where it was scrolled. The site opens on the
//! Components page; the Docs page keeps its page and scroll position while another is shown.
//!
//! # Themes
//!
//! The whole window is in one theme of `gc_themes::docs()` and one mode at a time; the viewer
//! starts in the default theme (the first) and applies a theme with `gc_showcase::apply_theme`,
//! so the light/dark switch stays within it. The theme menu and the Themes page switch it. The
//! Themes page has a card per theme, previewing it without applying it, the command that copies
//! the current one, and a board of live showcases (the host's board) that restyle at once.
//!
//! # Host
//!
//! A host performs the host duties of `gc-showcase` for its one window (register the font bundle
//! `gc_themes::fonts()`, init the Kit, select the theme mode, open the window, wrap the root view
//! in the Kit's `Root`) with [`Viewer`] as the view inside `Root`, and tells it which showcases
//! form the Themes page's board and where the card previews are. The viewer applies the default
//! theme in the mode the host selected, then mounts showcases inside itself: in an example panel
//! or on the board at the showcase's size instead of a window.
//!
//! An overlay showcase keeps its own behaviour: the command palette covers its example panel. A
//! dialog or sheet opened through the Kit's `Root` is drawn by the Kit over the whole window, not
//! inside the example panel (the Kit anchors both to the window), so the site keeps its own
//! controls usable over it: the top bar and a detail page's back link are drawn above the Kit's
//! dialogs (below its popups), and a sheet opens under the top bar, which the viewer declares as
//! the window's title bar (`Theme::sheet`). A dialog or sheet still open when the page changes is
//! closed with the showcase that opened it. The board mounts no overlay template.
//!
//! # Keyboard
//!
//! Tab moves through the top bar, then the sidebar, then the page: its links, pills, cards and
//! the controls of the showcases on it. Enter or Space activates the focused site control, the
//! theme's focus ring marks it while focus comes from the keyboard, and a control that gets focus
//! from the keyboard outside the visible part of its scrolled column is scrolled into view. Up and
//! Down move between the rows of a sidebar. The site holds focus itself when nothing else does, so
//! keys always reach the window: a page change moves focus that was on the old page to the site.

mod detail;
mod docs;
mod library;
mod pages;
mod themes;
mod thumbnail;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gc_showcase::Registry;
use gc_showcase::gpui_kit::component::input::{InputEvent, InputState};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};
use gc_showcase::gpui_kit::{
    AppContext as _, Context, Entity, FocusHandle, IntoElement, Render, ScrollHandle, Subscription,
    Window, point, px,
};

use detail::{Detail, DetailEvent};
use docs::Guide;
use library::Library;
use themes::{BoardItem, Look};
pub use thumbnail::Thumbnails;

/// Where a host gets the component categories from: category title → catalog component names,
/// in display order, as `gc_gallery::component_categories` answers.
pub type Categories = fn() -> Vec<(&'static str, Vec<&'static str>)>;

/// Where a host gets the Themes page's board from: showcase ids in display order, as
/// `gc_gallery::theme_board` answers.
pub type Board = fn() -> Vec<&'static str>;

/// The page the window shows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    /// The guide page `Guide` holds.
    Docs,
    Components,
    Templates,
    Themes,
    /// One entry, by index into `Library::entries`.
    Detail(usize),
}

pub struct Viewer {
    library: Rc<Library>,
    thumbnails: Thumbnails,
    /// Indexed by library entry. A grid card keeps its image only near the viewport.
    near_grid: Rc<[Cell<bool>]>,
    #[cfg(not(target_arch = "wasm32"))]
    pending_previews: std::collections::HashSet<String>,
    /// The themes the window can be shown in, the default first.
    looks: Rc<Vec<Look>>,
    /// Index into `looks` of the applied theme; `None` only when no theme is registered and the
    /// window is in the Kit's built-in theme.
    theme: Option<usize>,
    page: Page,
    /// The selected template category pill; `None` is All.
    template_filter: Option<&'static str>,
    search: Entity<InputState>,
    /// The sidebar search, trimmed and in lower case.
    query: String,
    detail: Entity<Detail>,
    guide: Guide,
    /// The board's showcases, in `Library::board` order, while the Themes page is shown.
    board: Vec<BoardItem>,
    components_scroll: ScrollHandle,
    templates_scroll: ScrollHandle,
    themes_scroll: ScrollHandle,
    detail_scroll: ScrollHandle,
    sidebar_scroll: ScrollHandle,
    /// Held by the whole site when no control is focused: GPUI sends keys to the focused element
    /// and its ancestors, and the Kit's `Root` moves focus on Tab only from inside its view.
    focus: FocusHandle,
    /// Contains the focus while it is in the top bar.
    chrome_focus: FocusHandle,
    /// Contains the focus while it is in the sidebar (of the Components or the Docs page).
    sidebar_focus: FocusHandle,
    /// The control last scrolled into view for getting focus from the keyboard.
    revealed: Rc<RefCell<Option<FocusHandle>>>,
    _subscriptions: Vec<Subscription>,
}

impl Viewer {
    /// Lists `registry`'s showcases under the templates of `gc_templates::TEMPLATES` and the
    /// components they show, grouped by `categories`, with card previews from `thumbnails` and
    /// `board` on the Themes page; applies the default theme of `gc_themes::docs()` in the
    /// current mode and opens on the Components page.
    pub fn new(
        registry: Registry,
        categories: Categories,
        board: Board,
        thumbnails: Thumbnails,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let library = Rc::new(Library::new(registry(), categories(), board()));
        let looks = Rc::new(themes::looks(gc_themes::docs()));
        let detail = cx.new(|_| Detail::new(library.clone()));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search components"));
        // The top bar is the window's title bar: a sheet a showcase opens starts under it.
        Theme::global_mut(cx).sheet.margin_top = px(pages::TOP_BAR_HEIGHT);
        // First in the tab order, so Tab from it reaches the top bar.
        let focus = cx.focus_handle().tab_index(pages::SITE_TAB_INDEX);
        window.focus(&focus, cx);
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
        let mut viewer = Self {
            near_grid: (0..library.entries.len())
                .map(|_| Cell::new(false))
                .collect(),
            library,
            thumbnails,
            #[cfg(not(target_arch = "wasm32"))]
            pending_previews: Default::default(),
            looks,
            theme: None,
            page: Page::Components,
            template_filter: None,
            search,
            query: String::new(),
            detail,
            guide: Guide::new(),
            board: Vec::new(),
            components_scroll: ScrollHandle::new(),
            templates_scroll: ScrollHandle::new(),
            themes_scroll: ScrollHandle::new(),
            detail_scroll: ScrollHandle::new(),
            sidebar_scroll: ScrollHandle::new(),
            focus,
            chrome_focus: cx.focus_handle(),
            sidebar_focus: cx.focus_handle(),
            revealed: Rc::default(),
            _subscriptions: subscriptions,
        };
        if !viewer.looks.is_empty() {
            viewer.select_theme(0, window, cx);
        }
        viewer
    }

    /// Open a gallery card by its cover showcase, or the live theme board for a theme card.
    pub fn open_preview(
        &mut self,
        theme: &str,
        cover: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(ix) = self.looks.iter().position(|look| look.doc.id == theme) {
            self.select_theme(ix, window, cx);
        }
        let Some(id) = cover else {
            self.go(Page::Themes, window, cx);
            return;
        };
        if let Some(entry) = (0..self.library.entries.len())
            .find(|&ix| self.library.cover(ix).is_some_and(|show| show.id == id))
        {
            self.open(entry, window, cx);
        }
    }

    /// Applies theme `ix` of `looks` to the window in the current mode.
    fn select_theme(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let mode = cx.theme().mode;
        // `looks` holds only themes the Kit reads with both variants, which is all
        // `apply_theme` needs.
        if gc_showcase::apply_theme(&self.looks[ix].doc.source, mode, Some(window), cx).is_ok() {
            self.theme = Some(ix);
            #[cfg(not(target_arch = "wasm32"))]
            self.prepare_previews(cx);
        }
        cx.notify();
    }

    /// The applied theme's id, which names its card previews.
    fn theme_id(&self) -> Option<&str> {
        self.theme.map(|ix| self.looks[ix].doc.id.as_str())
    }

    /// Opens `entry`'s detail page with its first showcase mounted, its sidebar row scrolled into
    /// view.
    fn open(&mut self, entry: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(window, cx);
        self.page = Page::Detail(entry);
        self.detail_scroll.set_offset(point(px(0.), px(0.)));
        if let Some(row) = self.matching_components().iter().position(|&e| e == entry) {
            // Row 0 is Overview.
            self.sidebar_scroll.scroll_to_item(row + 1);
        }
        self.detail
            .update(cx, |detail, cx| detail.show(entry, window, cx));
        cx.notify();
    }

    /// Shows a page that is not a detail page; the Themes page mounts its board.
    fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if page != self.page {
            self.leave(window, cx);
            self.page = page;
            if page == Page::Themes {
                self.mount_board(window, cx);
            }
        }
        cx.notify();
    }

    /// Unmounts what the shown page mounted (a detail page's showcase, the Themes page's board)
    /// and moves focus that was on it to the site.
    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.page {
            Page::Detail(_) => self
                .detail
                .update(cx, |detail, cx| detail.clear(window, cx)),
            Page::Themes => self.board.clear(),
            Page::Docs | Page::Components | Page::Templates => {}
        }
        self.settle_focus(window, cx);
    }

    /// Before the page's content changes: focus anywhere but the top bar and the sidebar, which
    /// stay, moves to the site. An element that is no longer drawn keeps the focus otherwise, and
    /// GPUI then sends keys to the window alone, where Tab does nothing and the browser takes the
    /// keyboard away from the page.
    fn settle_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if !(self.chrome_focus.contains_focused(window, cx)
            || self.sidebar_focus.contains_focused(window, cx))
        {
            window.focus(&self.focus, cx);
        }
    }

    /// From a detail page, the grid its entry is on, scrolled where it was left.
    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = match self.page {
            Page::Detail(entry) if self.library.entries[entry].is_template() => Page::Templates,
            Page::Detail(_) | Page::Components => Page::Components,
            page @ (Page::Docs | Page::Templates | Page::Themes) => page,
        };
        self.go(page, window, cx);
    }

    /// Switches between the current theme's light and dark variants.
    fn toggle_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mode = if cx.theme().is_dark() {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        Theme::change(mode, Some(window), cx);
        #[cfg(not(target_arch = "wasm32"))]
        self.prepare_previews(cx);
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
