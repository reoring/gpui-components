//! Master-detail page: a resizable list column — a search field over rows with a title, a
//! subtitle, a meta line (a date, a count) and an unread dot — beside a detail pane with the
//! selected item's header, its action buttons and a body view the application supplies, or a
//! "Nothing selected" state.
//!
//! The page holds the rows as plain [`Item`]s and filters them as you type ([`matching`]). A
//! click, or the arrow keys in the list, selects a row and emits [`MasterDetailEvent::Selected`];
//! the application answers with the item's body view through [`MasterDetail::set_body`] (until
//! then the pane shows the header only). The page never changes the items: to mark one read,
//! pass the updated list to [`MasterDetail::set_items`]. The divider between the columns drags
//! (Kit resizable panels).
//!
//! The rows are a virtualized `uniform_list`: a frame lays out only the rows in view, so a list
//! of tens of thousands of items costs what a screenful does. What the search finds is worked out
//! when the items or the query change, never per frame.
//!
//! # Use
//!
//! ```ignore
//! let page = cx.new(|cx| MasterDetail::new(items, actions, window, cx));
//! cx.subscribe(&page, |this, page, event: &MasterDetailEvent, cx| match event {
//!     MasterDetailEvent::Selected(id) => {
//!         let body = cx.new(|cx| MessageView::new(this.message(id), cx)).into();
//!         page.update(cx, |page, cx| page.set_body(body, cx));
//!         this.mark_read(id, cx); // then page.set_items(…)
//!     }
//!     MasterDetailEvent::Action { item, action } => this.run(action, item, cx),
//! })
//! .detach();
//! // In render, inside a parent with a definite size (a window, a main region):
//! div().size_full().child(page.clone())
//! ```
//!
//! Kit components need the window's root to be the Kit's `Root`; `gpui_kit::open_window` sets
//! that up. Icons are `gpui_kit::assets::IconName`s; outside the Kit's default set they need
//! `gpui_kit::assets::AllAssets` or an `AssetSource` that adds them.
//!
//! # Adapt
//!
//! - [`Item`]: what a row shows; [`matching`]: which fields the search reads.
//! - [`DetailAction`]s: the buttons in the detail header (reply, archive, delete…).
//! - The body: any view the application supplies. An object read as labelled fields, with copy
//!   buttons, is the `detail-panel` template.
//! - Rows are one height, `ROW_HEIGHT` rems: the title and the subtitle one line each, cut at
//!   the end; the accessible name of a row holds all of it ([`row_label`]). The selected row is
//!   filled with the theme's `sidebar.accent` and takes its label colour, as in `nav-list`; an
//!   unread row's title is semibold after a dot, and says "unread" in its accessible name, so
//!   the dot's colour is not the only sign.
//! - The selection stays while the search hides its row, and while its item is still listed
//!   after [`MasterDetail::set_items`].
//! - The detail header's title wraps, up to `TITLE_LINES` lines, then is cut; its tooltip and
//!   accessible name hold all of it. The subtitle wraps.
//! - `LIST_WIDTH`, `LIST_MIN_WIDTH`, `LIST_MAX_WIDTH`, `DETAIL_MIN_WIDTH`, and the copy
//!   constants (`SEARCH_PLACEHOLDER`, `NOTHING_SELECTED`, …).
//!
//! # Keys
//!
//! The list takes the focus (Tab, or a click on a row): Up and Down select the previous or next
//! row without wrapping, Page Up and Page Down move `PAGE_ROWS` rows, Home and End the first and
//! the last; each emits [`MasterDetailEvent::Selected`] and scrolls the row into view. The ring
//! of the focus is drawn on the selected row, apart from its fill. In the search field Enter
//! selects the selected row when it is found, else the first found, and moves the focus to the
//! list; Escape clears the search. The detail header's actions are Kit buttons.

use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::empty::{
    Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle,
};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme as _, Icon, ResizableState, Sizable as _, h_flex, h_resizable, resizable_panel,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, ClickEvent, Context, Div, ElementId, Entity,
    EventEmitter, FocusHandle, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    KeyDownEvent, ParentElement as _, Pixels, Render, Role, ScrollStrategy, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, UniformListScrollHandle, Window,
    div, px, rems, uniform_list,
};

const LIST_WIDTH: f32 = 320.;
const LIST_MIN_WIDTH: f32 = 240.;
const LIST_MAX_WIDTH: f32 = 480.;
const DETAIL_MIN_WIDTH: f32 = 320.;
/// The height of every row, in rems: its title and subtitle lines, and the space around them.
const ROW_HEIGHT: f32 = 3.5;
/// Room on the left of every row for the unread dot, in rems, so titles line up.
const DOT_GUTTER: f32 = 0.75;
/// How far Page Up and Page Down move the selection, in rows.
const PAGE_ROWS: usize = 10;
/// Lines of the detail header's title before it is cut.
const TITLE_LINES: usize = 3;
/// How much of the selected fill a hovered row gets.
const HOVER_OPACITY: f32 = 0.6;
const SEARCH_PLACEHOLDER: &str = "Search";
const LIST_LABEL: &str = "Items";
const NO_ITEMS: &str = "Nothing in the list";
const NOTHING_SELECTED: &str = "Nothing selected";
const CHOOSE_ONE: &str = "Choose an item in the list to see it here.";
/// What a row's accessible name ends with while it is unread.
const UNREAD: &str = "unread";

/// One row of the list. `id` must be unique.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: SharedString,
    pub title: SharedString,
    pub subtitle: SharedString,
    /// Short text at the right of the title, e.g. "9:41" or "3 files".
    pub meta: SharedString,
    pub unread: bool,
}

/// An icon button in the detail header; a click emits [`MasterDetailEvent::Action`].
#[derive(Clone)]
pub struct DetailAction {
    pub id: SharedString,
    pub icon: IconName,
    /// What the button does: its tooltip and its accessible name.
    pub tooltip: SharedString,
}

pub enum MasterDetailEvent {
    /// A row was clicked or reached with the keys; supply its body with
    /// [`MasterDetail::set_body`].
    Selected(SharedString),
    Action {
        item: SharedString,
        action: SharedString,
    },
}

/// Where the keys move the selection in a list of found rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Movement {
    Next,
    Previous,
    PageDown,
    PageUp,
    First,
    Last,
}

pub struct MasterDetail {
    items: Vec<Item>,
    actions: Vec<DetailAction>,
    selected: Option<SharedString>,
    body: Option<AnyView>,
    /// The search text the rows were found with.
    query: SharedString,
    /// Indices of the items the query finds, in list order; rebuilt when the items or the query
    /// change, never per frame.
    found: Vec<usize>,
    search: Entity<InputState>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    columns: Entity<ResizableState>,
    _search_events: Subscription,
}

impl EventEmitter<MasterDetailEvent> for MasterDetail {}

impl MasterDetail {
    pub fn new(
        items: Vec<Item>,
        actions: Vec<DetailAction>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(SEARCH_PLACEHOLDER)
                .clean_on_escape()
        });
        let _search_events = cx.subscribe_in(
            &search,
            window,
            |this, input, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.query = input.read(cx).value();
                    this.found = matching(&this.items, &this.query);
                    this.scroll.scroll_to_item(0, ScrollStrategy::Top);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.enter_from_search(window, cx),
                InputEvent::Focus | InputEvent::Blur => {}
            },
        );
        let found = matching(&items, "");
        Self {
            items,
            actions,
            selected: None,
            body: None,
            query: SharedString::default(),
            found,
            search,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            columns: cx.new(|_| ResizableState::default()),
            _search_events,
        }
    }

    /// Replace the rows. The selection stays while its item is still listed; otherwise the
    /// pane goes back to "Nothing selected".
    pub fn set_items(&mut self, items: Vec<Item>, cx: &mut Context<Self>) {
        self.items = items;
        self.found = matching(&self.items, &self.query);
        let listed = |id: &SharedString| self.items.iter().any(|item| &item.id == id);
        if !self.selected.as_ref().is_some_and(listed) {
            (self.selected, self.body) = (None, None);
        }
        cx.notify();
    }

    /// Select `id` (or nothing) from the application, with its body, without an event.
    pub fn select(
        &mut self,
        id: Option<SharedString>,
        body: Option<AnyView>,
        cx: &mut Context<Self>,
    ) {
        (self.selected, self.body) = (id, body);
        self.reveal_selected();
        cx.notify();
    }

    /// The body of the selected item, the answer to [`MasterDetailEvent::Selected`].
    pub fn set_body(&mut self, body: AnyView, cx: &mut Context<Self>) {
        self.body = Some(body);
        cx.notify();
    }

    /// Where the selected item is among the found rows, when it is found.
    fn selected_position(&self) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        self.found
            .iter()
            .position(|&ix| &self.items[ix].id == selected)
    }

    fn reveal_selected(&self) {
        if let Some(position) = self.selected_position() {
            self.scroll
                .scroll_to_item(position, ScrollStrategy::Nearest);
        }
    }

    /// Selects `id`, telling the application unless it already was.
    fn choose(&mut self, id: SharedString, cx: &mut Context<Self>) {
        if self.selected.as_ref() != Some(&id) {
            (self.selected, self.body) = (Some(id.clone()), None);
            cx.emit(MasterDetailEvent::Selected(id));
        }
        self.reveal_selected();
        cx.notify();
    }

    /// Selects the found row at `position`.
    fn choose_at(&mut self, position: usize, cx: &mut Context<Self>) {
        if let Some(&ix) = self.found.get(position) {
            let id = self.items[ix].id.clone();
            self.choose(id, cx);
        }
    }

    /// Enter in the search field: the selected row when it is found, else the first found; the
    /// focus moves to the list.
    fn enter_from_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.found.is_empty() {
            return;
        }
        let position = self.selected_position().unwrap_or(0);
        self.choose_at(position, cx);
        window.focus(&self.focus, cx);
    }

    fn key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let movement = match event.keystroke.key.as_str() {
            "down" => Movement::Next,
            "up" => Movement::Previous,
            "pagedown" => Movement::PageDown,
            "pageup" => Movement::PageUp,
            "home" => Movement::First,
            "end" => Movement::Last,
            _ => return,
        };
        if let Some(position) = step(self.found.len(), self.selected_position(), movement) {
            self.choose_at(position, cx);
        }
        cx.stop_propagation();
    }
}

/// Indices of the items `query` finds, in list order: every whitespace-separated word of the
/// query must occur, ignoring case, in the title, the subtitle or the meta. An empty query finds
/// every item.
pub fn matching(items: &[Item], query: &str) -> Vec<usize> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return (0..items.len()).collect();
    }
    items
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            let text = format!("{}\n{}\n{}", item.title, item.subtitle, item.meta).to_lowercase();
            words.iter().all(|word| text.contains(word.as_str()))
        })
        .map(|(ix, _)| ix)
        .collect()
}

/// A row as one line, for an accessibility client: its parts that are not empty, and that it is
/// unread.
pub fn row_label(item: &Item) -> SharedString {
    let mut parts: Vec<&str> = [&item.title, &item.subtitle, &item.meta]
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .map(SharedString::as_ref)
        .collect();
    if item.unread {
        parts.push(UNREAD);
    }
    parts.join(", ").into()
}

/// Where `movement` takes the selection among `len` found rows from `current`, without
/// wrapping; from no found selection, forward movements start at the first row and backward
/// ones at the last. `None` when nothing is found.
fn step(len: usize, current: Option<usize>, movement: Movement) -> Option<usize> {
    let last = len.checked_sub(1)?;
    Some(match (current.map(|c| c.min(last)), movement) {
        (_, Movement::First) => 0,
        (_, Movement::Last) => last,
        (None, Movement::Next | Movement::PageDown) => 0,
        (None, Movement::Previous | Movement::PageUp) => last,
        (Some(c), Movement::Next) => (c + 1).min(last),
        (Some(c), Movement::Previous) => c.saturating_sub(1),
        (Some(c), Movement::PageDown) => (c + PAGE_ROWS).min(last),
        (Some(c), Movement::PageUp) => c.saturating_sub(PAGE_ROWS),
    })
}

/// The colours of a row: the sidebar's, or its accent's for the selected row.
struct RowColors {
    fill: Hsla,
    hover: Hsla,
    text: Hsla,
    /// The subtitle and the meta: quieter than the title unless the row is selected.
    quiet: Hsla,
}

impl RowColors {
    fn new(selected: bool, cx: &App) -> Self {
        let theme = cx.theme();
        let (text, quiet) = if selected {
            let accent = theme.sidebar_accent_foreground;
            (accent, accent)
        } else {
            (theme.sidebar_foreground, theme.muted_foreground)
        };
        Self {
            fill: theme.sidebar_accent,
            hover: theme.sidebar_accent.opacity(HOVER_OPACITY),
            text,
            quiet,
        }
    }
}

/// The ring of the focus: inside the selected row, drawn while the list has the focus.
fn focus_ring(cx: &App) -> Div {
    let theme = cx.theme();
    div()
        .absolute()
        .inset_0()
        .border_1()
        .border_color(theme.ring)
        .rounded(theme.radius)
}

impl MasterDetail {
    /// The found rows at `range` of the list.
    fn render_rows(
        &self,
        range: Range<usize>,
        window: &Window,
        cx: &Context<Self>,
    ) -> Vec<AnyElement> {
        let focused = self.focus.is_focused(window);
        range
            .filter_map(|position| {
                let item = self.items.get(*self.found.get(position)?)?;
                Some(self.row(position, item, focused, cx))
            })
            .collect()
    }

    fn row(&self, position: usize, item: &Item, focused: bool, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let selected = self.selected.as_ref() == Some(&item.id);
        let colors = RowColors::new(selected, cx);
        let weight = match (item.unread, selected) {
            (true, _) => FontWeight::SEMIBOLD,
            (false, true) => FontWeight::MEDIUM,
            (false, false) => FontWeight::NORMAL,
        };
        let id = item.id.clone();
        let hover = colors.hover;
        let gutter = h_flex()
            .w(rems(DOT_GUTTER))
            .flex_shrink_0()
            .justify_center()
            .when(item.unread, |gutter| {
                gutter.child(div().size_1p5().rounded_full().bg(theme.primary))
            });
        div()
            .id(ElementId::from(SharedString::from(format!("item-{id}"))))
            .role(Role::ListBoxOption)
            .accessibility_id(SharedString::from(format!("master-detail.item.{id}")))
            .aria_label(row_label(item))
            .aria_selected(selected)
            .aria_position_in_set(position + 1)
            .aria_size_of_set(self.found.len())
            .when(selected, |row| row.aria_active_descendant())
            .w_full()
            .h(rems(ROW_HEIGHT))
            .px_1()
            .py_0p5()
            .cursor_pointer()
            .child(
                v_flex()
                    .relative()
                    .size_full()
                    .justify_center()
                    .gap_0p5()
                    .pr_2()
                    .rounded(theme.radius)
                    .text_color(colors.text)
                    .map(|row| {
                        if selected {
                            row.bg(colors.fill)
                        } else {
                            row.hover(move |row| row.bg(hover))
                        }
                    })
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                h_flex().flex_1().min_w_0().child(gutter).child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_sm()
                                        .font_weight(weight)
                                        .child(item.title.clone()),
                                ),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .text_color(colors.quiet)
                                    .child(item.meta.clone()),
                            ),
                    )
                    .child(
                        div()
                            .pl(rems(DOT_GUTTER))
                            .truncate()
                            .text_xs()
                            .text_color(colors.quiet)
                            .child(item.subtitle.clone()),
                    )
                    .when(focused && selected, |row| row.child(focus_ring(cx))),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                window.focus(&this.focus, cx);
                this.choose(id.clone(), cx);
            }))
            .into_any_element()
    }

    fn render_list(&self, cx: &Context<Self>) -> impl IntoElement {
        let rows = (!self.found.is_empty()).then(|| {
            uniform_list(
                "master-detail-list",
                self.found.len(),
                cx.processor(|this, range: Range<usize>, window, cx| {
                    this.render_rows(range, window, cx)
                }),
            )
            .size_full()
            .py_1()
            .track_scroll(&self.scroll)
        });
        let theme = cx.theme();
        let empty = self.found.is_empty().then(|| {
            let message = if self.query.trim().is_empty() {
                SharedString::from(NO_ITEMS)
            } else {
                format!("Nothing matches “{}”", self.query.trim()).into()
            };
            div()
                .id("master-detail-empty")
                .role(Role::Status)
                .aria_label(message.clone())
                .p_4()
                .text_sm()
                .text_center()
                .text_color(theme.muted_foreground)
                .whitespace_normal()
                .child(message)
        });
        v_flex()
            .size_full()
            .bg(theme.sidebar)
            .child(
                div().p_2().border_b_1().border_color(theme.border).child(
                    Input::new(&self.search)
                        .small()
                        .cleanable(true)
                        .aria_label(SEARCH_PLACEHOLDER)
                        .prefix(
                            Icon::new(IconName::Search)
                                .small()
                                .text_color(theme.muted_foreground),
                        ),
                ),
            )
            .child(
                div()
                    .id("master-detail-rows")
                    .role(Role::ListBox)
                    .aria_label(LIST_LABEL)
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .track_focus(&self.focus)
                    .tab_index(0)
                    .on_key_down(cx.listener(Self::key))
                    .children(rows)
                    .children(empty)
                    .vertical_scrollbar(&self.scroll),
            )
    }

    fn render_detail(&self, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let Some(item) = self
            .selected
            .as_ref()
            .and_then(|id| self.items.iter().find(|i| &i.id == id))
        else {
            return Empty::new()
                .header(
                    EmptyHeader::new()
                        .media(
                            EmptyMedia::new()
                                .with_variant(EmptyMediaVariant::Icon)
                                .child(Icon::new(IconName::Inbox)),
                        )
                        .title(EmptyTitle::new().child(NOTHING_SELECTED))
                        .description(EmptyDescription::new().child(CHOOSE_ONE)),
                )
                .into_any_element();
        };
        let actions = self.actions.iter().map(|action| {
            let (item, id) = (item.id.clone(), action.id.clone());
            Button::new(ElementId::from(SharedString::from(format!("detail-{id}"))))
                .ghost()
                .small()
                .icon(Icon::new(action.icon))
                .tooltip(action.tooltip.clone())
                .accessibility_label(action.tooltip.clone())
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(MasterDetailEvent::Action {
                        item: item.clone(),
                        action: id.clone(),
                    })
                }))
        });
        let tooltip = item.title.clone();
        v_flex()
            .size_full()
            .child(
                h_flex()
                    .flex_shrink_0()
                    .items_start()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(
                                div()
                                    .id("master-detail-title")
                                    .role(Role::Heading)
                                    .aria_level(2)
                                    .aria_label(item.title.clone())
                                    .min_w_0()
                                    .whitespace_normal()
                                    .line_clamp(TITLE_LINES)
                                    .text_ellipsis()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .tooltip(move |window, cx| {
                                        Tooltip::new(tooltip.clone()).build(window, cx)
                                    })
                                    .child(item.title.clone()),
                            )
                            .when(!item.subtitle.trim().is_empty(), |header| {
                                header.child(
                                    div()
                                        .min_w_0()
                                        .whitespace_normal()
                                        .text_sm()
                                        .text_color(theme.muted_foreground)
                                        .child(item.subtitle.clone()),
                                )
                            }),
                    )
                    .child(h_flex().flex_shrink_0().gap_1().children(actions)),
            )
            .child(div().flex_1().min_h_0().children(self.body.clone()))
            .into_any_element()
    }
}

impl Render for MasterDetail {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        // One `children` call: the group's `children` replaces the panels it was given before.
        let columns = h_resizable("master-detail-columns")
            .with_state(&self.columns)
            .children([
                resizable_panel()
                    .size(px(LIST_WIDTH))
                    .size_range(px(LIST_MIN_WIDTH)..px(LIST_MAX_WIDTH))
                    .child(self.render_list(cx)),
                resizable_panel()
                    .size_range(px(DETAIL_MIN_WIDTH)..Pixels::MAX)
                    .child(div().size_full().flex().child(self.render_detail(cx))),
            ]);
        div()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(columns)
    }
}

#[cfg(test)]
mod tests {
    use super::{Item, Movement, PAGE_ROWS, UNREAD, matching, row_label, step};

    fn item(title: &str, subtitle: &str, meta: &str) -> Item {
        Item {
            id: title.to_owned().into(),
            title: title.to_owned().into(),
            subtitle: subtitle.to_owned().into(),
            meta: meta.to_owned().into(),
            unread: false,
        }
    }

    #[test]
    fn every_word_must_occur_ignoring_case() {
        let items = [
            item("Quarterly report", "Grace Hopper", "Mon"),
            item("Lunch on Friday?", "Alan Turing", "Tue"),
            item("Report draft", "Ada Lovelace", "Wed"),
        ];
        assert_eq!(matching(&items, "report"), [0, 2]);
        assert_eq!(matching(&items, "REPORT ada"), [2]);
        assert_eq!(matching(&items, "tue"), [1]);
        assert!(matching(&items, "report turing").is_empty());
    }

    #[test]
    fn an_empty_query_finds_everything_in_order() {
        let items = [item("b", "", ""), item("a", "", "")];
        assert_eq!(matching(&items, ""), [0, 1]);
        assert_eq!(matching(&items, "   "), [0, 1]);
        assert!(matching(&[], "").is_empty());
    }

    #[test]
    fn a_row_reads_as_its_parts_and_says_when_it_is_unread() {
        let read = item("Grace Hopper", "Compiler review", "9:41");
        assert_eq!(
            row_label(&read).as_ref(),
            "Grace Hopper, Compiler review, 9:41"
        );
        let unread = Item {
            unread: true,
            subtitle: " ".into(),
            ..read
        };
        assert_eq!(
            row_label(&unread).to_string(),
            format!("Grace Hopper, 9:41, {UNREAD}")
        );
    }

    #[test]
    fn the_keys_move_the_selection_without_wrapping() {
        assert_eq!(step(5, Some(2), Movement::Next), Some(3));
        assert_eq!(step(5, Some(4), Movement::Next), Some(4));
        assert_eq!(step(5, Some(0), Movement::Previous), Some(0));
        assert_eq!(step(5, Some(3), Movement::First), Some(0));
        assert_eq!(step(5, Some(1), Movement::Last), Some(4));
        assert_eq!(
            step(PAGE_ROWS * 3, Some(1), Movement::PageDown),
            Some(1 + PAGE_ROWS)
        );
        assert_eq!(step(5, Some(1), Movement::PageDown), Some(4));
        assert_eq!(step(5, Some(3), Movement::PageUp), Some(0));
    }

    #[test]
    fn without_a_found_selection_the_keys_start_at_an_end() {
        assert_eq!(step(5, None, Movement::Next), Some(0));
        assert_eq!(step(5, None, Movement::PageDown), Some(0));
        assert_eq!(step(5, None, Movement::Previous), Some(4));
        assert_eq!(step(5, None, Movement::PageUp), Some(4));
        assert_eq!(step(0, None, Movement::Next), None);
        assert_eq!(step(0, Some(3), Movement::First), None);
    }
}
