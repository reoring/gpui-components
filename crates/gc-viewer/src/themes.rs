//! The themes the site can be shown in, and the Themes page: a hero with the command that copies
//! the current theme, a card per theme that previews it without applying it, and a board of live
//! showcases that restyle the moment a theme is picked.

use std::cell::Cell;
use std::rc::Rc;

use gc_contract::ThemeDoc;
use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::clipboard::Clipboard;
use gc_showcase::gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, Theme, ThemeConfig, ThemeMode, ThemeSet, h_flex, v_flex,
};
use gc_showcase::gpui_kit::prelude::FluentBuilder as _;
use gc_showcase::gpui_kit::{
    Anchor, AnyElement, AnyView, App, Bounds, Context, Div, FocusHandle, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, SharedString, Styled as _,
    Window, canvas, div, px, relative,
};

use crate::Viewer;
use crate::pages::{
    Grid, PAGE_PADDING, content_column, control_focus, hero_frame, live_frame, live_frame_inset,
    surface,
};

/// Height of a theme card's preview tile.
const TILE_HEIGHT: f32 = 176.;
/// Size of the type sample.
const SAMPLE_SIZE: f32 = 46.;
/// Space between board items, across and down.
const BOARD_GAP: f32 = 20.;
/// Height of the caption above a board item, with the space under it.
const CAPTION_HEIGHT: f32 = 28.;

/// What a theme card shows of one variant, resolved by the Kit from the theme file alone.
pub(crate) struct Preview {
    font_family: SharedString,
    radius: Pixels,
    background: Hsla,
    foreground: Hsla,
    muted_foreground: Hsla,
    border: Hsla,
    /// The key colours, strongest first: primary, foreground, accent, secondary, border,
    /// background.
    swatches: [Hsla; 6],
    primary: Hsla,
    primary_foreground: Hsla,
    secondary: Hsla,
    secondary_foreground: Hsla,
}

impl Preview {
    /// The variant as the Kit draws it, from a detached theme so the active one is untouched.
    fn new(config: ThemeConfig) -> Self {
        let mut theme = Theme::default();
        theme.apply_config(&Rc::new(config));
        Self {
            font_family: theme.font_family.clone(),
            radius: theme.radius,
            background: theme.background,
            foreground: theme.foreground,
            muted_foreground: theme.muted_foreground,
            border: theme.border,
            swatches: [
                theme.primary,
                theme.foreground,
                theme.accent,
                theme.secondary,
                theme.border,
                theme.background,
            ],
            primary: theme.primary,
            primary_foreground: theme.primary_foreground,
            secondary: theme.secondary,
            secondary_foreground: theme.secondary_foreground,
        }
    }
}

/// One theme the site can be shown in.
pub(crate) struct Look {
    pub doc: ThemeDoc,
    light: Preview,
    dark: Preview,
}

impl Look {
    /// The theme, or `None` when the Kit cannot read it or it lacks a variant (it then cannot be
    /// applied either).
    fn new(doc: ThemeDoc) -> Option<Self> {
        let set: ThemeSet = serde_json::from_str(&doc.source).ok()?;
        let variant = |dark: bool| {
            set.themes
                .iter()
                .find(|config| config.mode.is_dark() == dark)
                .cloned()
                .map(Preview::new)
        };
        Some(Self {
            light: variant(false)?,
            dark: variant(true)?,
            doc,
        })
    }

    fn preview(&self, mode: ThemeMode) -> &Preview {
        if mode.is_dark() {
            &self.dark
        } else {
            &self.light
        }
    }

    /// The command that copies the theme file into an application.
    pub fn command(&self) -> String {
        format!("gpc theme {} --out themes/", self.doc.id)
    }
}

/// The themes of `docs` the Kit can apply, in their order (the default first).
pub(crate) fn looks(docs: Vec<ThemeDoc>) -> Vec<Look> {
    docs.into_iter().filter_map(Look::new).collect()
}

/// Items of the given sizes in rows of columns no wider than `width`, `gap` apart: rows, each a
/// list of columns, each a list of indices into `sizes` from top to bottom.
///
/// Items are taken in order. Each row opens with the next item; a new column takes the first
/// later item that still fits the row's width, and the last column takes the first later item
/// that fits under it when at least half of that item stays within the row's height, widening the
/// column into the row's free width if it needs to. An item wider than `width` has a row alone.
pub(crate) fn pack(sizes: &[(f32, f32)], width: f32, gap: f32) -> Vec<Vec<Vec<usize>>> {
    struct Column {
        items: Vec<usize>,
        width: f32,
        height: f32,
    }
    let mut left: Vec<usize> = (0..sizes.len()).collect();
    let mut rows = Vec::new();
    while !left.is_empty() {
        let first = left.remove(0);
        let (w, h) = sizes[first];
        let mut columns = vec![Column {
            items: vec![first],
            width: w,
            height: h,
        }];
        let (mut used, mut height) = (w, h);
        loop {
            let last = columns.last_mut().expect("a row has a column");
            let free = width - used;
            let under = left.iter().position(|&ix| {
                let (w, h) = sizes[ix];
                w <= last.width + free && last.height + gap + h / 2. <= height
            });
            if let Some(pos) = under {
                let ix = left.remove(pos);
                let (w, h) = sizes[ix];
                used += (w - last.width).max(0.);
                last.width = last.width.max(w);
                last.height += gap + h;
                last.items.push(ix);
                height = height.max(last.height);
                continue;
            }
            let beside = left
                .iter()
                .position(|&ix| used + gap + sizes[ix].0 <= width);
            let Some(pos) = beside else { break };
            let ix = left.remove(pos);
            let (w, h) = sizes[ix];
            used += gap + w;
            height = height.max(h);
            columns.push(Column {
                items: vec![ix],
                width: w,
                height: h,
            });
        }
        rows.push(columns.into_iter().map(|column| column.items).collect());
    }
    rows
}

/// One showcase on the board. Only an item near the visible part of the page is drawn live; the
/// others keep their place, frame and state with nothing drawn inside, so the page costs no more
/// per frame than the items in view (a GPUI window lays out and paints every element it is
/// given, scrolled out of view or not).
pub(crate) struct BoardItem {
    view: AnyView,
    /// Where the item's frame was in the window in the last frame; `None` before its first.
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

/// Whether a frame at `bounds` is within a window height of the window's visible area.
pub(super) fn near_view(bounds: Bounds<Pixels>, window: &Window) -> bool {
    let height = window.viewport_size().height;
    bounds.bottom() > -height && bounds.top() < height * 2.
}

impl Viewer {
    /// Builds the board's showcases into the window; they stay mounted while the page is shown.
    pub(crate) fn mount_board(&mut self, window: &mut Window, cx: &mut App) {
        let library = self.library.clone();
        self.board = library
            .board
            .iter()
            .map(|&ix| BoardItem {
                view: (library.showcases[ix].build)(window, cx),
                bounds: Rc::default(),
            })
            .collect();
    }

    /// The Themes page `main` wide: hero, theme cards, and the board below them.
    pub(crate) fn themes_page(
        &self,
        main: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let looks = self.looks.clone();
        let grid = Grid::new(main);
        let current = self.theme.map(|ix| &looks[ix]);
        let actions = match current {
            Some(look) => self.copy_pill(look, cx).into_any_element(),
            None => div().into_any_element(),
        };
        let description = match looks.len() {
            0 => "No theme is registered yet.".to_owned(),
            count => format!(
                "{count} looks for every template and component. Pick one and the whole site \
                 restyles; copy its file into your application and make it your own."
            ),
        };
        let cards = (0..looks.len())
            .map(|ix| self.theme_card(ix, window, cx))
            .collect();

        v_flex()
            .w_full()
            .child(
                content_column()
                    .child(hero_frame("Themes", description, actions, cx))
                    .child(grid.rows(cards)),
            )
            .when(!self.board.is_empty(), |page| {
                page.child(self.board_band(main, window, cx))
            })
    }

    /// The command for the current theme in a pill, with a button that copies it.
    fn copy_pill(&self, look: &Look, cx: &App) -> Div {
        let theme = cx.theme();
        let command = SharedString::from(look.command());
        h_flex()
            .pl_4()
            .pr_1p5()
            .py_1()
            .gap_2()
            .rounded_full()
            .bg(theme.secondary)
            .text_color(theme.secondary_foreground)
            .child(
                div()
                    .font_family(theme.mono_font_family.clone())
                    .text_sm()
                    .child(command.clone()),
            )
            .child(
                Clipboard::new("copy-theme-command")
                    .small()
                    .value(command)
                    .tooltip("Copy command"),
            )
    }

    /// The card of theme `ix`: a tile in the theme's own colours, type and radius (resolved from
    /// its file for the current mode), its name and description.
    fn theme_card(&self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let look = &self.looks[ix];
        let preview = look.preview(theme.mode);
        let selected = self.theme == Some(ix);
        let swatch = |colour: Hsla| div().flex_1().h_full().bg(colour);
        let chip = |label: &'static str, bg: Hsla, fg: Hsla| {
            div()
                .px_3()
                .py_1()
                .rounded(preview.radius)
                .bg(bg)
                .text_color(fg)
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .child(label)
        };

        let tile = v_flex()
            .h(px(TILE_HEIGHT))
            .w_full()
            .p_5()
            .justify_between()
            .overflow_hidden()
            .rounded(theme.radius_lg * 2.)
            .bg(preview.background)
            .text_color(preview.foreground)
            .font_family(preview.font_family.clone())
            .map(|tile| {
                if selected {
                    tile.border_2().border_color(theme.primary)
                } else {
                    tile.border_1()
                        .border_color(preview.border)
                        .group_hover("theme-card", |tile| {
                            tile.border_color(theme.muted_foreground)
                        })
                }
            })
            .child(
                h_flex()
                    .items_start()
                    .justify_between()
                    .child(
                        v_flex()
                            .gap_1()
                            .child(
                                div()
                                    .text_size(px(SAMPLE_SIZE))
                                    .line_height(relative(1.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Aa"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(preview.muted_foreground)
                                    .child(preview.font_family.clone()),
                            ),
                    )
                    .child(
                        v_flex()
                            .items_end()
                            .gap_2()
                            .child(chip(
                                "Continue",
                                preview.primary,
                                preview.primary_foreground,
                            ))
                            .child(chip(
                                "Cancel",
                                preview.secondary,
                                preview.secondary_foreground,
                            )),
                    ),
            )
            .child(
                h_flex()
                    .h(px(22.))
                    .w_full()
                    .overflow_hidden()
                    .rounded(preview.radius)
                    .border_1()
                    .border_color(preview.border)
                    .children(preview.swatches.map(swatch)),
            );

        let card = v_flex()
            .id(("theme-card", ix))
            .group("theme-card")
            .w_full()
            .gap_3()
            .rounded(theme.radius_lg * 2.)
            .cursor_pointer()
            .child(tile)
            .child(
                v_flex()
                    .w_full()
                    .gap_0p5()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(look.doc.title.clone()),
                            )
                            .when(selected, |name| {
                                name.child(
                                    Icon::new(IconName::Check).small().text_color(theme.primary),
                                )
                            }),
                    )
                    .child(
                        div()
                            .w_full()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(look.doc.summary.clone()),
                    ),
            );
        let focus = control_focus(("theme-card-focus", ix), window, cx);
        let scroll = Some(&self.themes_scroll);
        self.control(card, focus, scroll, window, cx, move |this, window, cx| {
            this.select_theme(ix, window, cx)
        })
        .into_any_element()
    }

    /// The band below the cards: the board's live showcases at their own sizes, packed into
    /// rows across the main column `main` wide.
    fn board_band(&self, main: Pixels, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let library = self.library.clone();
        let width = f32::from(main) - 2. * PAGE_PADDING;
        let inset = 2. * f32::from(live_frame_inset(cx));
        let sizes: Vec<(f32, f32)> = library
            .board
            .iter()
            .map(|&ix| {
                let (w, h) = library.showcases[ix].size;
                (w as f32 + inset, h as f32 + inset + CAPTION_HEIGHT)
            })
            .collect();
        let title = self.theme.map_or("the Kit's theme".to_owned(), |ix| {
            self.looks[ix].doc.title.clone()
        });
        let caption_focus: Vec<FocusHandle> = (0..library.board.len())
            .map(|slot| control_focus(("board-caption-focus", slot), window, cx))
            .collect();
        let window = &*window;

        let item = |slot: usize, cx: &mut Context<Self>| {
            let ix = library.board[slot];
            let showcase = &library.showcases[ix];
            let entry = library.entry_of(ix);
            let caption = h_flex()
                .id(("board-caption", slot))
                .h(px(CAPTION_HEIGHT - 8.))
                .gap_2()
                .rounded(theme.radius)
                .text_sm()
                .child(div().font_weight(FontWeight::MEDIUM).child(showcase.title))
                .children(entry.map(|entry| {
                    div()
                        .text_color(theme.muted_foreground)
                        .child(library.entries[entry].kind_line())
                }));
            let caption = match entry {
                Some(entry) => self.control(
                    caption
                        .cursor_pointer()
                        .hover(|caption| caption.text_color(theme.primary)),
                    caption_focus[slot].clone(),
                    Some(&self.themes_scroll),
                    window,
                    cx,
                    move |this, window, cx| this.open(entry, window, cx),
                ),
                None => caption,
            };
            let BoardItem { view, bounds } = &self.board[slot];
            let live = bounds.get().is_some_and(|bounds| near_view(bounds, window));
            let place = bounds.clone();
            // Records where the frame is; when that brings it nearer or farther than this frame
            // assumed, the next frame draws it the other way.
            let tracker = canvas(
                move |bounds, window, _| {
                    place.set(Some(bounds));
                    if near_view(bounds, window) != live {
                        window.on_next_frame(|window, _| window.refresh());
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full();
            // At most the board's width when the window is narrower than the showcase.
            v_flex().flex_none().gap_2().child(caption).child(
                live_frame(showcase.size, cx)
                    .max_w(px(width))
                    .when(theme.shadow, |frame| frame.shadow_md())
                    .child(tracker)
                    .when(live, |frame| frame.child(view.clone())),
            )
        };

        let rows: Vec<Div> = pack(&sizes, width, BOARD_GAP)
            .into_iter()
            .map(|columns| {
                h_flex()
                    .w_full()
                    .justify_center()
                    .items_start()
                    .gap(px(BOARD_GAP))
                    .children(columns.into_iter().map(|items| {
                        v_flex()
                            .flex_none()
                            .items_start()
                            .gap(px(BOARD_GAP))
                            .children(items.into_iter().map(|slot| item(slot, cx)))
                    }))
            })
            .collect();

        v_flex()
            .w_full()
            .mt_16()
            .px(px(PAGE_PADDING))
            .pt_12()
            .pb_16()
            .gap(px(BOARD_GAP))
            .bg(surface(cx))
            .border_t_1()
            .border_color(theme.border)
            .child(
                v_flex()
                    .items_center()
                    .gap_2()
                    .pb_4()
                    .child(
                        div()
                            .text_size(px(28.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("Live in {title}")),
                    )
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .text_center()
                            .child(
                                "Templates and components running right here: click and type \
                                 into them. Pick another theme and they restyle at once.",
                            ),
                    ),
            )
            .children(rows)
    }

    /// The theme menu of the top bar: the current theme's name, opening the list of themes.
    pub(crate) fn theme_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let current = self.theme?;
        let view = cx.entity();
        let titles: Vec<String> = self
            .looks
            .iter()
            .map(|look| look.doc.title.clone())
            .collect();
        Some(
            Button::new("theme-menu")
                .ghost()
                .icon(IconName::Palette)
                .label(self.looks[current].doc.title.clone())
                .dropdown_caret(true)
                .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                    titles.iter().enumerate().fold(menu, |menu, (ix, title)| {
                        let view = view.clone();
                        menu.item(
                            PopupMenuItem::new(title.clone())
                                .checked(ix == current)
                                .on_click(move |_, window, cx| {
                                    view.update(cx, |this, cx| this.select_theme(ix, window, cx))
                                }),
                        )
                    })
                })
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{BOARD_GAP, pack};

    /// The board of `gc_gallery::theme_board` with 28 px captions, in its order.
    const BOARD: [(f32, f32); 7] = [
        (1100., 788.), // dashboard-page
        (560., 748.),  // sign-in-page
        (680., 588.),  // settings-form
        (440., 788.),  // chat-panel
        (640., 596.),  // alert-variants
        (740., 300.),  // button-variants
        (1040., 558.), // data-table-page
    ];

    #[test]
    fn the_board_packs_into_rows_of_columns() {
        let expected = vec![
            vec![vec![0]],
            vec![vec![1], vec![2]],
            vec![vec![3], vec![4, 5]],
            vec![vec![6]],
        ];
        // The main column of a 1365 and a 1568 px window, without its padding; frames inset
        // by nothing (a square theme) up to 6 px a side (an 18 px large radius).
        for inset in [0., 12.] {
            let board = BOARD.map(|(w, h)| (w + inset, h + inset));
            assert_eq!(pack(&board, 1285., BOARD_GAP), expected, "inset {inset}");
            assert_eq!(pack(&board, 1488., BOARD_GAP), expected, "inset {inset}");
        }
    }

    #[test]
    fn a_narrow_board_is_one_column_and_keeps_every_item() {
        let rows = pack(&BOARD, 900., 24.);
        let mut items: Vec<usize> = rows.iter().flatten().flatten().copied().collect();
        assert!(rows.iter().all(|row| row.len() == 1), "{rows:?}");
        items.sort();
        assert_eq!(items, (0..BOARD.len()).collect::<Vec<_>>());
    }

    #[test]
    fn a_later_item_fills_a_row_before_earlier_ones_that_do_not_fit() {
        let rows = pack(&[(600., 100.), (700., 100.), (300., 100.)], 1000., 20.);
        assert_eq!(rows, [vec![vec![0], vec![2]], vec![vec![1]]]);
    }
}
