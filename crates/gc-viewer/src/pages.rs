//! The site's pages: the top bar, the components sidebar, the two grid pages with their heroes
//! and cards, and the frame of the detail page. The Themes page is in `themes`, the Docs page in
//! `docs`.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::input::Input;
use gc_showcase::gpui_kit::component::scroll::ScrollableElement as _;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::prelude::FluentBuilder as _;
use gc_showcase::gpui_kit::{
    AnyElement, App, ClickEvent, Context, Div, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, ParentElement as _, Pixels, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, div, img, point, px, relative, size,
};

use crate::thumbnail::{Thumbnail, Thumbnails, fit, is_opaque, natural_size};
use crate::{Page, Viewer};

const TOP_BAR_HEIGHT: f32 = 60.;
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
                let (article, outline) = self.docs_page(main_width, !with_sidebar, cx);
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

        v_flex()
            .size_full()
            .bg(background)
            .text_color(foreground)
            .font_family(font)
            .child(self.top_bar(viewport >= px(VERSION_MIN_WINDOW), cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .items_start()
                    .when(with_sidebar, |row| {
                        row.child(match self.page {
                            Page::Docs => self.docs_sidebar(cx),
                            _ => self.sidebar(cx),
                        })
                    })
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

    fn top_bar(&self, with_version: bool, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let current = match self.page {
            Page::Detail(entry) if self.library.entries[entry].is_template() => Page::Templates,
            Page::Detail(_) => Page::Components,
            page => page,
        };
        let link = |id: &'static str, label: &'static str, page: Page, cx: &mut Context<Self>| {
            let theme = cx.theme();
            let active = current == page;
            div()
                .id(id)
                .px_3()
                .py_1p5()
                .rounded(theme.radius)
                .cursor_pointer()
                .text_color(if active {
                    theme.foreground
                } else {
                    theme.muted_foreground
                })
                .when(active, |link| link.font_weight(FontWeight::SEMIBOLD))
                .hover(|link| link.text_color(theme.foreground))
                .on_click(
                    cx.listener(move |this, _: &ClickEvent, window, cx| this.go(page, window, cx)),
                )
                .child(label)
        };
        let dark = theme.is_dark();
        let (muted, border) = (theme.muted_foreground, theme.border);
        let theme_menu = self.theme_menu(cx);

        h_flex()
            .flex_none()
            .h(px(TOP_BAR_HEIGHT))
            .w_full()
            .px_5()
            .border_b_1()
            .border_color(border)
            .child(
                h_flex()
                    .flex_1()
                    .gap_2p5()
                    .child(mark(cx))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(crate::TITLE)),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap_2()
                    .child(link("nav-docs", "Docs", Page::Docs, cx))
                    .child(link("nav-components", "Components", Page::Components, cx))
                    .child(link("nav-templates", "Templates", Page::Templates, cx))
                    .child(link("nav-themes", "Themes", Page::Themes, cx)),
            )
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

    fn sidebar(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let selected = match self.page {
            Page::Detail(entry) => Some(entry),
            Page::Docs | Page::Components | Page::Templates | Page::Themes => None,
        };
        let row = sidebar_row;

        let matches = self.matching_components();
        let mut rows: Vec<AnyElement> = vec![
            row(("overview", 0), "Overview".into(), selected.is_none(), cx)
                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                    this.components_scroll.set_offset(point(px(0.), px(0.)));
                    this.go(Page::Components, window, cx);
                }))
                .into_any_element(),
        ];
        rows.extend(matches.iter().map(|&entry| {
            row(
                ("component", entry),
                self.library.entries[entry].title().into(),
                selected == Some(entry),
                cx,
            )
            .on_click(
                cx.listener(move |this, _: &ClickEvent, window, cx| this.open(entry, window, cx)),
            )
            .into_any_element()
        }));
        if matches.is_empty() {
            rows.push(
                div()
                    .px_3()
                    .py_2()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(format!("No component matches “{}”.", self.query))
                    .into_any_element(),
            );
        }

        v_flex()
            .flex_none()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .child(
                div().p_3().child(
                    Input::new(&self.search).cleanable(true).prefix(
                        Icon::new(IconName::Search)
                            .small()
                            .text_color(theme.muted_foreground),
                    ),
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
        let pill = |id: (&'static str, usize),
                    label: &'static str,
                    filter: Option<&'static str>,
                    cx: &mut Context<Self>| {
            let theme = cx.theme();
            let active = self.template_filter == filter;
            div()
                .id(id)
                .px_4()
                .py_1p5()
                .rounded_full()
                .cursor_pointer()
                .when(active, |pill| {
                    pill.bg(theme.secondary).font_weight(FontWeight::MEDIUM)
                })
                .when(!active, |pill| {
                    pill.text_color(theme.muted_foreground)
                        .hover(|pill| pill.text_color(theme.foreground))
                })
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.template_filter = filter;
                    cx.notify();
                }))
                .child(label)
        };
        let mut pills = vec![pill(("category", 0), "All", None, cx)];
        pills.extend(
            library
                .template_categories
                .iter()
                .enumerate()
                .map(|(ix, &category)| pill(("category", ix + 1), category, Some(category), cx)),
        );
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
        let preview = self.preview(entry, bounds, window, cx);
        v_flex()
            .id(("component-card", entry))
            .group("card")
            .gap_2p5()
            .cursor_pointer()
            .on_click(
                cx.listener(move |this, _: &ClickEvent, window, cx| this.open(entry, window, cx)),
            )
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
            )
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
        let preview = self.preview(entry, bounds, window, cx);
        let item = &self.library.entries[entry];
        v_flex()
            .id(("template-card", entry))
            .group("card")
            .gap_3()
            .cursor_pointer()
            .on_click(
                cx.listener(move |this, _: &ClickEvent, window, cx| this.open(entry, window, cx)),
            )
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
            )
            .into_any_element()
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
