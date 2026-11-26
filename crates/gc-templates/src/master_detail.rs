//! Master-detail page: a resizable list column — a search field over rows with a title, a
//! subtitle, a meta line (a date, a count) and an unread dot — beside a detail pane with the
//! selected item's header, its action buttons and a body view the application supplies, or a
//! "Nothing selected" state.
//!
//! The page holds the rows as plain [`Item`]s and filters them as you type ([`matching`]). A
//! click selects a row and emits [`MasterDetailEvent::Selected`]; the application answers with
//! the item's body view through [`MasterDetail::set_body`] (until then the pane shows the
//! header only). The page never changes the items: to mark one read, pass the updated list to
//! [`MasterDetail::set_items`]. The divider between the columns drags (Kit resizable panels).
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
//! - `LIST_WIDTH`, `LIST_MIN_WIDTH`, `LIST_MAX_WIDTH`, `DETAIL_MIN_WIDTH`, and the copy
//!   constants (`SEARCH_PLACEHOLDER`, `NOTHING_SELECTED`, …).

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::empty::{
    Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle,
};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::list::ListItem;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{
    ActiveTheme as _, Icon, ResizableState, Sizable as _, h_flex, h_resizable, resizable_panel,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AnyView, AppContext as _, Context, ElementId, Entity, EventEmitter, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, SharedString,
    Styled as _, Subscription, Window, div, px,
};

const LIST_WIDTH: f32 = 320.;
const LIST_MIN_WIDTH: f32 = 240.;
const LIST_MAX_WIDTH: f32 = 480.;
const DETAIL_MIN_WIDTH: f32 = 320.;
/// Room on the left of every row for the unread dot, so titles line up.
const DOT_GUTTER: f32 = 12.;
const SEARCH_PLACEHOLDER: &str = "Search";
const NOTHING_SELECTED: &str = "Nothing selected";
const CHOOSE_ONE: &str = "Choose an item in the list to see it here.";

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
    pub tooltip: SharedString,
}

pub enum MasterDetailEvent {
    /// A row was clicked; supply its body with [`MasterDetail::set_body`].
    Selected(SharedString),
    Action {
        item: SharedString,
        action: SharedString,
    },
}

pub struct MasterDetail {
    items: Vec<Item>,
    actions: Vec<DetailAction>,
    selected: Option<SharedString>,
    body: Option<AnyView>,
    search: Entity<InputState>,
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
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(SEARCH_PLACEHOLDER));
        let _search_events = cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if let InputEvent::Change = event {
                cx.notify();
            }
        });
        Self {
            items,
            actions,
            selected: None,
            body: None,
            search,
            columns: cx.new(|_| ResizableState::default()),
            _search_events,
        }
    }

    /// Replace the rows. The selection stays while its item is still listed; otherwise the
    /// pane goes back to "Nothing selected".
    pub fn set_items(&mut self, items: Vec<Item>, cx: &mut Context<Self>) {
        self.items = items;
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
        cx.notify();
    }

    /// The body of the selected item, the answer to [`MasterDetailEvent::Selected`].
    pub fn set_body(&mut self, body: AnyView, cx: &mut Context<Self>) {
        self.body = Some(body);
        cx.notify();
    }

    fn click(&mut self, id: SharedString, cx: &mut Context<Self>) {
        if self.selected.as_ref() != Some(&id) {
            (self.selected, self.body) = (Some(id.clone()), None);
            cx.emit(MasterDetailEvent::Selected(id));
            cx.notify();
        }
    }
}

/// Indices of the items `query` finds, in list order: every whitespace-separated word of the
/// query must occur, ignoring case, in the title, the subtitle or the meta. An empty query finds
/// every item.
pub fn matching(items: &[Item], query: &str) -> Vec<usize> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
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

impl MasterDetail {
    fn row(&self, item: &Item, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let id = item.id.clone();
        let weight = if item.unread {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::NORMAL
        };
        ListItem::new(ElementId::from(SharedString::from(format!("item-{id}"))))
            .selected(self.selected.as_ref() == Some(&item.id))
            .rounded(theme.radius)
            .py_2()
            .pl_1()
            .child(
                h_flex()
                    .items_start()
                    .child(
                        h_flex()
                            .w(px(DOT_GUTTER))
                            .h_5()
                            .flex_shrink_0()
                            .justify_center()
                            .when(item.unread, |gutter| {
                                gutter.child(div().size_1p5().rounded_full().bg(theme.primary))
                            }),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_sm()
                                            .font_weight(weight)
                                            .child(item.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .flex_shrink_0()
                                            .text_xs()
                                            .text_color(theme.muted_foreground)
                                            .child(item.meta.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(item.subtitle.clone()),
                            ),
                    ),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.click(id.clone(), cx)))
            .into_any_element()
    }

    fn render_list(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let query = self.search.read(cx).value();
        let found = matching(&self.items, &query);
        let rows: Vec<AnyElement> = found
            .iter()
            .map(|&ix| self.row(&self.items[ix], cx))
            .collect();
        v_flex()
            .size_full()
            .bg(theme.sidebar)
            .child(
                div().p_2().border_b_1().border_color(theme.border).child(
                    Input::new(&self.search).small().cleanable(true).prefix(
                        Icon::new(IconName::Search)
                            .small()
                            .text_color(theme.muted_foreground),
                    ),
                ),
            )
            .child(
                div()
                    .id("master-detail-rows")
                    .flex_1()
                    .min_h_0()
                    .child(
                        v_flex()
                            .gap_0p5()
                            .p_1()
                            .children(rows)
                            .when(found.is_empty(), |list| {
                                list.child(
                                    div()
                                        .p_4()
                                        .text_sm()
                                        .text_center()
                                        .text_color(theme.muted_foreground)
                                        .child(format!("Nothing matches “{}”", query.trim())),
                                )
                            }),
                    )
                    .overflow_y_scrollbar(),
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
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(MasterDetailEvent::Action {
                        item: item.clone(),
                        action: id.clone(),
                    })
                }))
        });
        v_flex()
            .size_full()
            .child(
                h_flex()
                    .flex_shrink_0()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(item.title.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child(item.subtitle.clone()),
                            ),
                    )
                    .child(h_flex().gap_1().children(actions)),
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
    use super::{Item, matching};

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
    }
}
