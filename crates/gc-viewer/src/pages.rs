//! The site's pages: the top bar, the components sidebar, the two grid pages with their heroes
//! and cards, and the frame of the detail page. The Themes page is in `themes`, the Docs page in
//! `docs`.

use std::cell::RefCell;
use std::rc::Rc;

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::base::POPUP_PRIORITY;
use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::input::Input;
use gc_showcase::gpui_kit::component::scroll::ScrollableElement as _;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, ThemeStyled as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::prelude::FluentBuilder as _;
use gc_showcase::gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, FocusHandle, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, Keystroke, ParentElement as _, Pixels,
    ScrollHandle, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Window,
    canvas, deferred, div, img, point, px, relative, size,
};

use crate::thumbnail::{Thumbnail, Thumbnails, fit, is_opaque, natural_size};
use crate::{Page, Viewer};

pub(crate) const TOP_BAR_HEIGHT: f32 = 60.;
/// Paint order of the top bar: after the Kit's dialogs, which a showcase opens over the whole
/// window (deferred at 10 plus their layer), so the site stays usable under one; before popups,
/// so the theme menu and a showcase's menus open over it.
const TOP_BAR_PRIORITY: usize = POPUP_PRIORITY / 2;
/// Paint order of a detail page's back link: over the Kit's dialogs like the top bar, under the
/// top bar, which covers it when the page scrolls it away.
pub(crate) const BACK_LINK_PRIORITY: usize = TOP_BAR_PRIORITY - 1;
/// Place in the tab order of the top bar, the sidebar and a detail page's back link: before the
/// page (0), whatever order they are drawn in. The site itself, which holds focus when nothing
/// else does, comes before all of them.
pub(crate) const SITE_TAB_INDEX: isize = -3;
const TOP_BAR_TAB_INDEX: isize = -2;
pub(crate) const SIDEBAR_TAB_INDEX: isize = -1;
/// Room kept between a control scrolled into view and the edge of its column.
const REVEAL_MARGIN: f32 = 24.;
/// Room a scrolled list leaves around its rows for their focus ring (the Kit's is 3 px wide),
/// which the list would otherwise clip.
pub(crate) const RING_ROOM: f32 = 4.;
pub(crate) const SIDEBAR_WIDTH: f32 = 272.;
/// Narrower windows hide the sidebar; the grid keeps every component.
const SIDEBAR_MIN_WINDOW: f32 = 960.;
/// Narrower windows leave the Kit version out of the top bar, so the navigation keeps its room.
const VERSION_MIN_WINDOW: f32 = 1120.;
const SIDEBAR_ROW_HEIGHT: f32 = 34.;
/// Space between the main column's content and the window or sidebar edge.
pub(crate) const PAGE_PADDING: f32 = 40.;
const CONTENT_MAX_WIDTH: f32 = 1240.;
/// Below this content width the grids have two columns instead of three.
const THREE_COLUMNS_MIN: f32 = 760.;
const GRID_GAP: f32 = 20.;
const GRID_ROW_GAP: f32 = 32.;
/// Height of a card's preview over its width.
const PREVIEW_RATIO: f32 = 0.62;
/// Space around a component inside its tile.
const TILE_PADDING: f32 = 24.;
/// Space around a template's page inside its frame.
const FRAME_PADDING: f32 = 12.;
const HERO_TITLE_SIZE: f32 = 52.;
/// Widest a hero's description runs before it wraps.
const HERO_TEXT_MAX_WIDTH: f32 = 680.;
const SECTION_TITLE_SIZE: f32 = 24.;
const MARK_SIZE: f32 = 26.;
/// What a hero's first pill shows: how to add the Kit to an application.
const INSTALL: &str = "cargo add gpui-kit";

/// How wide the grid's cards are in a main column `main` wide.
#[derive(Clone, Copy)]
pub(crate) struct Grid {
    columns: usize,
    card_width: Pixels,
}

impl Grid {
    pub(crate) fn new(main: Pixels) -> Self {
        let content = (main - px(2. * PAGE_PADDING)).min(px(CONTENT_MAX_WIDTH));
        let columns = if content >= px(THREE_COLUMNS_MIN) {
            3
        } else {
            2
        };
        let gaps = px(GRID_GAP) * (columns - 1) as f32;
        Self {
            columns,
            card_width: ((content - gaps) / columns as f32).max(px(1.)),
        }
    }

    fn preview_height(&self) -> Pixels {
        self.card_width * PREVIEW_RATIO
    }

    /// `cards` in rows; a short last row keeps the card width with empty cells.
    pub(crate) fn rows(&self, cards: Vec<AnyElement>) -> Div {
        let mut cards = cards.into_iter().peekable();
        let mut rows = Vec::new();
        while cards.peek().is_some() {
            let row: Vec<AnyElement> = cards.by_ref().take(self.columns).collect();
            let empty = self.columns - row.len();
            rows.push(
                h_flex()
                    .w_full()
                    .items_start()
                    .gap(px(GRID_GAP))
                    .children(
                        row.into_iter()
                            .map(|card| div().flex_1().min_w_0().child(card)),
                    )
                    .children((0..empty).map(|_| div().flex_1())),
            );
        }
        v_flex().w_full().gap(px(GRID_ROW_GAP)).children(rows)
    }
}

impl Viewer {
    pub(crate) fn render_site(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (background, foreground, font) = {
            let theme = cx.theme();
            (
                theme.background,
                theme.foreground,
                theme.font_family.clone(),
            )
        };
        let viewport = window.viewport_size().width;
        let with_sidebar = viewport >= px(SIDEBAR_MIN_WINDOW)
            && match self.page {
                Page::Docs | Page::Components => true,
                Page::Templates | Page::Themes => false,
                Page::Detail(entry) => !self.library.entries[entry].is_template(),
            };
        let main_width = if with_sidebar {
            viewport - px(SIDEBAR_WIDTH)
        } else {
            viewport
        };
        let grid = Grid::new(main_width);

        // The Docs page's outline stays beside the scrolled article, over the main column.
        let mut aside = None;
        let (scroll, content): (ScrollHandle, AnyElement) = match self.page {
            Page::Docs => {
                let (article, outline) = self.docs_page(main_width, !with_sidebar, window, cx);
                aside = outline;
                (self.guide.scroll.clone(), article)
            }
            Page::Components => (
                self.components_scroll.clone(),
                self.components_page(grid, window, cx).into_any_element(),
            ),
            Page::Templates => (
                self.templates_scroll.clone(),
                self.templates_page(grid, window, cx).into_any_element(),
            ),
            // The board runs the full width of the main column, past the content's width.
            Page::Themes => (
                self.themes_scroll.clone(),
                self.themes_page(main_width, window, cx).into_any_element(),
            ),
            Page::Detail(_) => (
                self.detail_scroll.clone(),
                div().pt_8().child(self.detail.clone()).into_any_element(),
            ),
        };
        let main = div()
            .id("main")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .map(|main| match self.page {
                Page::Themes | Page::Docs => main.child(content),
                _ => main.child(content_column().pb_24().child(content)),
            });

        let top_bar = self.top_bar(viewport >= px(VERSION_MIN_WINDOW), window, cx);
        let sidebar = with_sidebar.then(|| match self.page {
            Page::Docs => self.docs_sidebar(window, cx),
            _ => self.sidebar(window, cx),
        });
        v_flex()
            .track_focus(&self.focus)
            .size_full()
            .bg(background)
            .text_color(foreground)
            .font_family(font)
            .child(deferred(top_bar).with_priority(TOP_BAR_PRIORITY))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .items_start()
                    .children(sidebar)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(main)
                            .children(aside)
                            .vertical_scrollbar(&scroll),
                    ),
            )
    }

    /// The top bar: product, navigation, Kit version, theme menu and mode switch. Drawn over
    /// what showcases open on the window (see [`TOP_BAR_PRIORITY`]), so it takes the pointer
    /// from them and paints its own background.
    fn top_bar(&self, with_version: bool, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let current = match self.page {
            Page::Detail(entry) if self.library.entries[entry].is_template() => Page::Templates,
            Page::Detail(_) => Page::Components,
            page => page,
        };
        let (background, foreground, muted, border, radius, dark) = {
            let theme = cx.theme();
            (
                theme.background,
                theme.foreground,
                theme.muted_foreground,
                theme.border,
                theme.radius,
                theme.is_dark(),
            )
        };
        let pages = [
            ("Docs", Page::Docs),
            ("Components", Page::Components),
            ("Templates", Page::Templates),
            ("Themes", Page::Themes),
        ];
        let links: Vec<Stateful<Div>> = pages
            .into_iter()
            .enumerate()
            .map(|(ix, (label, page))| {
                let active = current == page;
                let link = div()
                    .id(("nav", ix))
                    .px_3()
                    .py_1p5()
                    .rounded(radius)
                    .cursor_pointer()
                    .text_color(if active { foreground } else { muted })
                    .when(active, |link| link.font_weight(FontWeight::SEMIBOLD))
                    .hover(|link| link.text_color(foreground))
                    .child(label);
                let focus = control_focus(("nav-focus", ix), window, cx);
                self.control(link, focus, None, window, cx, move |this, window, cx| {
                    this.go(page, window, cx)
                })
            })
            .collect();
        let theme_menu = self.theme_menu(cx);

        h_flex()
            .track_focus(&self.chrome_focus)
            .tab_group()
            .tab_index(TOP_BAR_TAB_INDEX)
            .occlude()
            .flex_none()
            .h(px(TOP_BAR_HEIGHT))
            .w_full()
            .px_5()
            .bg(background)
            .border_b_1()
            .border_color(border)
            .child(
                h_flex()
                    .flex_1()
                    .gap_2p5()
                    .child(mark(cx))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(crate::TITLE)),
            )
            .child(h_flex().flex_none().gap_2().children(links))
            .child(
                h_flex()
                    .flex_1()
                    .justify_end()
                    .gap_2()
                    .when(with_version, |end| {
                        end.child(
                            div()
                                .pr_1()
                                .text_sm()
                                .text_color(muted)
                                .child(format!("GPUI Kit {}", gc_contract::KIT_VERSION)),
                        )
                    })
                    .children(theme_menu)
                    .child(
                        Button::new("mode")
                            .ghost()
                            .icon(if dark { IconName::Sun } else { IconName::Moon })
                            .tooltip(if dark { "Light mode" } else { "Dark mode" })
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.toggle_mode(window, cx)
                            })),
                    ),
            )
    }

    fn sidebar(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let muted = cx.theme().muted_foreground;
        let selected = match self.page {
            Page::Detail(entry) => Some(entry),
            Page::Docs | Page::Components | Page::Templates | Page::Themes => None,
        };

        // Overview (`None`), then the components the search matches.
        let matches = self.matching_components();
        let targets: Vec<Option<usize>> = std::iter::once(None)
            .chain(matches.iter().copied().map(Some))
            .collect();
        let focus: Rc<[FocusHandle]> = targets
            .iter()
            .map(|&target| {
                let key = match target {
                    None => ElementId::from("overview-focus"),
                    Some(entry) => ("component-focus", entry).into(),
                };
                control_focus(key, window, cx)
            })
            .collect();
        let mut rows: Vec<AnyElement> = targets
            .iter()
            .enumerate()
            .map(|(ix, &target)| {
                let row = match target {
                    None => sidebar_row(("overview", 0), "Overview".into(), selected.is_none(), cx),
                    Some(entry) => sidebar_row(
                        ("component", entry),
                        self.library.entries[entry].title().into(),
                        selected == Some(entry),
                        cx,
                    ),
                };
                self.control(
                    row,
                    focus[ix].clone(),
                    Some(&self.sidebar_scroll),
                    window,
                    cx,
                    move |this, window, cx| match target {
                        None => {
                            this.components_scroll.set_offset(point(px(0.), px(0.)));
                            this.go(Page::Components, window, cx);
                        }
                        Some(entry) => this.open(entry, window, cx),
                    },
                )
                .on_key_down(arrow_keys(focus.clone(), ix))
                .into_any_element()
            })
            .collect();
        if matches.is_empty() {
            rows.push(
                div()
                    .px_3()
                    .py_2()
                    .text_sm()
                    .text_color(muted)
                    .child(format!("No component matches “{}”.", self.query))
                    .into_any_element(),
            );
        }

        v_flex()
            .track_focus(&self.sidebar_focus)
            .tab_group()
            .tab_index(SIDEBAR_TAB_INDEX)
            .flex_none()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .child(
                // The list's top padding makes up the search's bottom padding.
                div().px_3().pt_3().pb(px(12. - RING_ROOM)).child(
                    Input::new(&self.search)
                        .cleanable(true)
                        .prefix(Icon::new(IconName::Search).small().text_color(muted)),
                ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("sidebar")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.sidebar_scroll)
                            .px_3()
                            .pt(px(RING_ROOM))
                            .pb_6()
                            .children(rows),
                    )
                    .vertical_scrollbar(&self.sidebar_scroll),
            )
    }

    fn components_page(&self, grid: Grid, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let library = self.library.clone();
        let sections: Vec<Div> = library
            .component_sections
            .iter()
            .map(|section| {
                let cards = section
                    .entries
                    .iter()
                    .map(|&entry| self.component_card(entry, grid, window, cx))
                    .collect();
                v_flex()
                    .gap_5()
                    .child(section_title(section.title))
                    .child(grid.rows(cards))
            })
            .collect();
        v_flex()
            .child(hero(
                "Components",
                format!(
                    "{} GPUI Kit components, each shown live with its variants and states.",
                    library.components_by_title.len()
                ),
                "gpc component <Name>",
                cx,
            ))
            .child(divider(cx))
            .child(v_flex().pt_10().gap_12().children(sections))
    }

    fn templates_page(&self, grid: Grid, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let library = self.library.clone();
        let (secondary, foreground, muted) = {
            let theme = cx.theme();
            (theme.secondary, theme.foreground, theme.muted_foreground)
        };
        let filters = std::iter::once(("All", None)).chain(
            library
                .template_categories
                .iter()
                .map(|&category| (category, Some(category))),
        );
        let pills: Vec<Stateful<Div>> = filters
            .enumerate()
            .map(|(ix, (label, filter))| {
                let active = self.template_filter == filter;
                let pill = div()
                    .id(("category", ix))
                    .px_4()
                    .py_1p5()
                    .rounded_full()
                    .cursor_pointer()
                    .when(active, |pill| {
                        pill.bg(secondary).font_weight(FontWeight::MEDIUM)
                    })
                    .when(!active, |pill| {
                        pill.text_color(muted)
                            .hover(|pill| pill.text_color(foreground))
                    })
                    .child(label);
                let focus = control_focus(("category-focus", ix), window, cx);
                let scroll = Some(&self.templates_scroll);
                self.control(pill, focus, scroll, window, cx, move |this, _, cx| {
                    this.template_filter = filter;
                    cx.notify();
                })
            })
            .collect();
        let cards = library
            .template_entries()
            .filter(|&entry| {
                self.template_filter
                    .is_none_or(|category| library.entries[entry].category == category)
            })
            .map(|entry| self.template_card(entry, grid, window, cx))
            .collect();
        v_flex()
            .child(hero(
                "Templates",
                format!(
                    "{} pages, overlays and blocks to copy into an application and make your own.",
                    library.template_entries().count()
                ),
                "gpc template <id> --out src/",
                cx,
            ))
            .child(
                h_flex()
                    .flex_wrap()
                    .justify_center()
                    .gap_1()
                    .pb_10()
                    .children(pills),
            )
            .child(grid.rows(cards))
    }

    fn component_card(
        &self,
        entry: usize,
        grid: Grid,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let bounds = size(
            grid.card_width - px(2. * TILE_PADDING),
            grid.preview_height() - px(2. * TILE_PADDING),
        );
        let preview = self.grid_preview(entry, bounds, window, cx);
        let card = v_flex()
            .id(("component-card", entry))
            .group("card")
            .gap_2p5()
            .rounded(theme.radius_lg * 2.)
            .cursor_pointer()
            .child(
                div()
                    .w_full()
                    .h(grid.preview_height())
                    .flex()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .rounded(theme.radius_lg * 2.)
                    .border_1()
                    .border_color(surface(cx))
                    .bg(surface(cx))
                    .group_hover("card", |tile| tile.border_color(theme.border))
                    .child(preview),
            )
            .child(
                div()
                    .text_sm()
                    .truncate()
                    .child(self.library.entries[entry].title()),
            );
        let focus = control_focus(("component-card-focus", entry), window, cx);
        let scroll = Some(&self.components_scroll);
        self.control(card, focus, scroll, window, cx, move |this, window, cx| {
            this.open(entry, window, cx)
        })
        .into_any_element()
    }

    fn template_card(
        &self,
        entry: usize,
        grid: Grid,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let bounds = size(
            grid.card_width - px(2. * FRAME_PADDING),
            grid.preview_height() - px(2. * FRAME_PADDING),
        );
        let preview = self.grid_preview(entry, bounds, window, cx);
        let item = &self.library.entries[entry];
        let card = v_flex()
            .id(("template-card", entry))
            .group("card")
            .gap_3()
            .rounded(theme.radius_lg * 2.)
            .cursor_pointer()
            .child(
                div()
                    .w_full()
                    .h(grid.preview_height())
                    .flex()
                    .items_center()
                    .justify_center()
                    .overflow_hidden()
                    .rounded(theme.radius_lg * 2.)
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.background)
                    .group_hover("card", |frame| frame.border_color(theme.muted_foreground))
                    .child(preview),
            )
            .child(
                v_flex()
                    .gap_0p5()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .child(item.title()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(item.kind_line()),
                    ),
            );
        let focus = control_focus(("template-card-focus", entry), window, cx);
        let scroll = Some(&self.templates_scroll);
        self.control(card, focus, scroll, window, cx, move |this, window, cx| {
            this.open(entry, window, cx)
        })
        .into_any_element()
    }

    // GPUI lays out the entire scroll column. Track the fixed-size tile, not the image inside
    // it, so starting or cancelling a load cannot move the tile across the visibility boundary.
    fn grid_preview(
        &self,
        entry: usize,
        bounds: gc_showcase::gpui_kit::Size<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let near = self.near_grid.clone();
        let visible = near[entry].get();
        let tracker = canvas(
            move |bounds, window, _| {
                let next = crate::themes::near_view(bounds, window);
                if near[entry].replace(next) != next {
                    window.request_animation_frame();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(tracker)
            .when(visible, |tile| {
                tile.child(self.preview(entry, bounds, window, cx))
            })
    }

    /// The card preview of `entry` fitted into `bounds`: its first showcase's image, a note when
    /// that image is missing, or nothing while it loads.
    fn preview(
        &self,
        entry: usize,
        bounds: gc_showcase::gpui_kit::Size<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(cover) = self.library.cover(entry) else {
            return note("No showcase yet".into(), None, cx).into_any_element();
        };
        let Some(theme_id) = self.theme_id() else {
            return note("No theme registered".into(), None, cx).into_any_element();
        };
        #[cfg(not(target_arch = "wasm32"))]
        if !self.pending_previews.is_empty()
            && self.pending_previews.contains(&Thumbnails::file(
                theme_id,
                cover.id,
                theme.is_dark(),
            ))
        {
            return note("Generating preview…".into(), None, cx).into_any_element();
        }
        match self
            .thumbnails
            .load(theme_id, cover.id, theme.is_dark(), window, cx)
        {
            Thumbnail::Loading => div().into_any_element(),
            Thumbnail::Missing => note(
                "Preview not built".into(),
                Some(format!(
                    "{}{} (scripts/build-web.sh renders it)",
                    self.thumbnails.location(),
                    Thumbnails::file(theme_id, cover.id, theme.is_dark()),
                )),
                cx,
            )
            .into_any_element(),
            Thumbnail::Ready(image) => {
                let drawn = fit(natural_size(&image), bounds);
                let opaque = is_opaque(&image) && !self.library.entries[entry].is_template();
                img(image)
                    .w(drawn.width)
                    .h(drawn.height)
                    .when(opaque, |scene| scene.rounded(theme.radius_lg))
                    .into_any_element()
            }
        }
    }

    /// `element` as a site control: Tab stops at it (it takes `focus`), the theme's focus ring
    /// marks it while it holds focus that came from the keyboard, and a click, Enter or Space
    /// runs `activate`. With `scroll`, the column that handle scrolls brings the control into
    /// view when it gets focus from the keyboard.
    pub(crate) fn control(
        &self,
        element: Stateful<Div>,
        focus: FocusHandle,
        scroll: Option<&ScrollHandle>,
        window: &Window,
        cx: &mut Context<Self>,
        activate: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        let ring = focus.is_focused(window) && window.last_input_was_keyboard();
        let activate = Rc::new(activate);
        let on_key = activate.clone();
        element
            .track_focus(&focus)
            .when(ring, |control| control.focus_ring_style(window, cx))
            .children(scroll.map(|scroll| reveal(focus, scroll.clone(), self.revealed.clone())))
            .on_click(
                cx.listener(move |this, _: &ClickEvent, window, cx| activate(this, window, cx)),
            )
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if is_activation(&event.keystroke) {
                    cx.stop_propagation();
                    on_key(this, window, cx);
                }
            }))
    }
}

/// The focus handle of a site control, kept as element state under `key` while the control is
/// drawn; Tab stops at it.
pub(crate) fn control_focus(
    key: impl Into<ElementId>,
    window: &mut Window,
    cx: &mut App,
) -> FocusHandle {
    window
        .use_keyed_state(key, cx, |_, cx| cx.focus_handle().tab_stop(true))
        .read(cx)
        .clone()
}

/// Whether `keystroke` activates the focused control, as a click does: Enter or Space alone.
fn is_activation(keystroke: &Keystroke) -> bool {
    !keystroke.modifiers.modified() && matches!(keystroke.key.as_str(), "enter" | "space")
}

/// The row Up or Down moves to from row `ix` of `len`; `None` for any other key and at either
/// end.
fn step(ix: usize, len: usize, keystroke: &Keystroke) -> Option<usize> {
    if keystroke.modifiers.modified() {
        return None;
    }
    match keystroke.key.as_str() {
        "down" => (ix + 1 < len).then_some(ix + 1),
        "up" => ix.checked_sub(1),
        _ => None,
    }
}

/// The key listener of row `ix` of a sidebar whose rows take `rows`: Up and Down focus the row
/// above and below.
pub(crate) fn arrow_keys(
    rows: Rc<[FocusHandle]>,
    ix: usize,
) -> impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static {
    move |event, window, cx| {
        if let Some(next) = step(ix, rows.len(), &event.keystroke) {
            cx.stop_propagation();
            window.focus(&rows[next], cx);
        }
    }
}

/// Placed in a control (absolutely, filling it): when the control gets focus from the keyboard
/// outside the visible part of the column `scroll` scrolls, scrolls the column so the control
/// is in view, `REVEAL_MARGIN` from its edge. Once per time the control gets focus, so the
/// column still scrolls freely while it keeps it. `revealed` is the control last brought into
/// view.
fn reveal(
    focus: FocusHandle,
    scroll: ScrollHandle,
    revealed: Rc<RefCell<Option<FocusHandle>>>,
) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            let mut last = revealed.borrow_mut();
            let is_last = last.as_ref() == Some(&focus);
            if !focus.is_focused(window) {
                if is_last {
                    *last = None;
                }
                return;
            }
            if is_last || !window.last_input_was_keyboard() {
                return;
            }
            *last = Some(focus.clone());
            let view = scroll.bounds();
            let margin = px(REVEAL_MARGIN);
            let shift = if bounds.top() < view.top() {
                view.top() + margin - bounds.top()
            } else if bounds.bottom() > view.bottom() {
                view.bottom() - margin - bounds.bottom()
            } else {
                return;
            };
            let mut offset = scroll.offset();
            offset.y = (offset.y + shift).min(px(0.)).max(-scroll.max_offset().y);
            scroll.set_offset(offset);
            window.on_next_frame(|window, _| window.refresh());
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

/// A row of a page's sidebar: `label` on one line, marked when `active`.
pub(crate) fn sidebar_row(
    id: (&'static str, usize),
    label: SharedString,
    active: bool,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    div()
        .id(id)
        .h(px(SIDEBAR_ROW_HEIGHT))
        .flex_none()
        .flex()
        .items_center()
        .px_3()
        .rounded(theme.radius)
        .text_sm()
        .cursor_pointer()
        .when(active, |row| {
            row.bg(theme.secondary).font_weight(FontWeight::MEDIUM)
        })
        .when(!active, |row| row.hover(|row| row.bg(theme.secondary)))
        .child(div().truncate().child(label))
}

/// The product mark: a square of four dots in the theme's primary colours, its corners a little
/// rounder than the theme's controls.
fn mark(cx: &App) -> Div {
    let theme = cx.theme();
    let dot = || div().size_1p5().rounded_full().bg(theme.primary_foreground);
    v_flex()
        .size(px(MARK_SIZE))
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(3.))
        .rounded((theme.radius * 1.2).min(px(MARK_SIZE / 2.)))
        .bg(theme.primary)
        .child(h_flex().gap(px(3.)).child(dot()).child(dot()))
        .child(h_flex().gap(px(3.)).child(dot()).child(dot()))
}

/// A page's content column: the main column's width up to the content's, centred, padded.
pub(crate) fn content_column() -> Div {
    div()
        .w_full()
        .max_w(px(CONTENT_MAX_WIDTH + 2. * PAGE_PADDING))
        .mx_auto()
        .px(px(PAGE_PADDING))
}

/// A grid page's centred heading: title, one line of description, and the `gpc` command for
/// its entries beside how to add the Kit.
fn hero(title: &'static str, description: String, command: &'static str, cx: &App) -> Div {
    let theme = cx.theme();
    let pill = |text: &'static str, filled: bool| {
        div()
            .px_4()
            .py_2()
            .rounded_full()
            .font_family(theme.mono_font_family.clone())
            .text_sm()
            .when(filled, |pill| {
                pill.bg(theme.primary).text_color(theme.primary_foreground)
            })
            .when(!filled, |pill| pill.bg(theme.secondary))
            .child(text)
    };
    let actions = h_flex()
        .gap_3()
        .child(pill(INSTALL, true))
        .child(pill(command, false));
    hero_frame(title, description, actions, cx)
}

/// A page's centred heading: title, description, and `actions` under them.
pub(crate) fn hero_frame(
    title: &'static str,
    description: String,
    actions: impl IntoElement,
    cx: &App,
) -> Div {
    v_flex()
        .items_center()
        .gap_4()
        .pt_16()
        .pb_10()
        .child(
            div()
                .text_size(px(HERO_TITLE_SIZE))
                .line_height(relative(1.1))
                .font_weight(FontWeight::BOLD)
                .child(title),
        )
        .child(
            div()
                .max_w(px(HERO_TEXT_MAX_WIDTH))
                .text_lg()
                .text_color(cx.theme().muted_foreground)
                .text_center()
                .child(description),
        )
        .child(div().pt_2().child(actions))
}

/// The soft surface previews sit on: the theme's quietest filled colour, a step off the page
/// background (neutral-100 on white, neutral-900 on near-black in the Kit's default themes).
/// The Kit has no token by that name; its tab bar background is that colour in both modes.
pub(crate) fn surface(cx: &App) -> Hsla {
    cx.theme().tab_bar
}

/// The frame a showcase is mounted live in, `size` being the showcase's own: bordered, rounded
/// like the theme's large surfaces, on the theme's background. GPUI clips a child to the
/// frame's rectangle, not to its rounded corners, so the showcase is inset just far enough that
/// its square corners stay inside them; the inset shows the showcase's own background colour.
pub(crate) fn live_frame(size: (u32, u32), cx: &App) -> Div {
    let theme = cx.theme();
    let inset = live_frame_inset(cx);
    div()
        .flex_none()
        .w(px(size.0 as f32) + inset * 2.)
        .h(px(size.1 as f32) + inset * 2.)
        .p(inset)
        .relative()
        .overflow_hidden()
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .bg(theme.background)
}

/// How far [`live_frame`] insets its showcase: where a square corner meets a corner arc of the
/// theme's large radius `r`, `r (1 - 1/√2)` along each edge.
pub(crate) fn live_frame_inset(cx: &App) -> Pixels {
    (cx.theme().radius_lg * (1. - std::f32::consts::FRAC_1_SQRT_2)).ceil()
}

fn divider(cx: &App) -> Div {
    div().w_full().h_px().bg(cx.theme().border)
}

fn section_title(title: &'static str) -> Div {
    div()
        .text_size(px(SECTION_TITLE_SIZE))
        .font_weight(FontWeight::SEMIBOLD)
        .child(title)
}

/// Muted centred text in place of a preview, with an optional smaller second line.
fn note(text: SharedString, detail: Option<String>, cx: &App) -> Div {
    let theme = cx.theme();
    v_flex()
        .max_w_full()
        .px_4()
        .gap_1()
        .items_center()
        .text_sm()
        .text_color(theme.muted_foreground)
        .child(text)
        .children(detail.map(|detail| div().text_xs().text_center().child(detail)))
}

#[cfg(test)]
mod tests {
    use super::{is_activation, step};
    use gc_showcase::gpui_kit::Keystroke;

    fn key(source: &'static str) -> Keystroke {
        Keystroke::parse(source).expect("a keystroke")
    }

    #[test]
    fn enter_and_space_alone_activate_a_control() {
        assert!(is_activation(&key("enter")));
        assert!(is_activation(&key("space")));
        assert!(!is_activation(&key("ctrl-enter")));
        assert!(!is_activation(&key("shift-space")));
        assert!(!is_activation(&key("tab")));
        assert!(!is_activation(&key("a")));
    }

    #[test]
    fn up_and_down_move_between_rows_and_stop_at_the_ends() {
        assert_eq!(step(0, 3, &key("down")), Some(1));
        assert_eq!(step(1, 3, &key("down")), Some(2));
        assert_eq!(step(2, 3, &key("down")), None);
        assert_eq!(step(2, 3, &key("up")), Some(1));
        assert_eq!(step(0, 3, &key("up")), None);
        assert_eq!(step(1, 3, &key("shift-down")), None);
        assert_eq!(step(1, 3, &key("left")), None);
    }
}
