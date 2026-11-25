//! Kanban board: ordered cards, explicit move menus and advisory work-in-progress limits.
//!
//! # Use
//! Mount `cx.new(|_| KanbanBoard::new(title, columns))` in a sized region under the Kit `Root`.
//! Subscribe to `BoardEvent`: moves are already applied to the view's owned copy; persist them
//! in the application. `AddRequested(column_id)` asks the application for a card; hand it back
//! with `append_card`. All column ids and all card ids must be unique. `columns()` reads the copy.
//!
//! # Adapt
//! Change card content and the column width. Tags and assignee initials are optional plain data.
//! Limits are advisory (strictly greater than the limit is over), not a prohibition on moves.
//! Move menus intentionally replace drag-and-drop, so the same operations work from a keyboard.
//!
//! # Keys
//! Tab to a card's Move button; Enter opens the Kit menu, arrow keys choose, Enter applies.
//! Move up/down reorder within a column. Move to another column appends to that column.

use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, EventEmitter, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, Styled as _, Window, div, px,
};

const COLUMN_WIDTH: f32 = 248.;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub id: u64,
    pub title: SharedString,
    pub tags: Vec<SharedString>,
    pub assignee: Option<SharedString>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    pub id: u64,
    pub title: SharedString,
    pub limit: Option<usize>,
    pub cards: Vec<Card>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardMove {
    pub card: u64,
    pub from: u64,
    pub to: u64,
    pub index: usize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardEvent {
    Moved(CardMove),
    AddRequested(u64),
    Added { card: u64, column: u64 },
}

pub fn over_limit(column: &Column) -> bool {
    column.limit.is_some_and(|limit| column.cards.len() > limit)
}
/// Move to a final, zero-based position. Indices beyond the end append. Missing ids and no-ops
/// return None without mutating anything; source order of all other cards stays unchanged.
pub fn move_card(columns: &mut [Column], card: u64, target: u64, index: usize) -> Option<CardMove> {
    let to = columns.iter().position(|column| column.id == target)?;
    let (from, at) = columns.iter().enumerate().find_map(|(ix, column)| {
        column
            .cards
            .iter()
            .position(|item| item.id == card)
            .map(|at| (ix, at))
    })?;
    let last = columns[to].cards.len() - usize::from(from == to);
    let index = index.min(last);
    if from == to && at == index {
        return None;
    }
    let item = columns[from].cards.remove(at);
    columns[to].cards.insert(index, item);
    Some(CardMove {
        card,
        from: columns[from].id,
        to: target,
        index,
    })
}

pub struct KanbanBoard {
    title: SharedString,
    columns: Vec<Column>,
}
impl EventEmitter<BoardEvent> for KanbanBoard {}
impl KanbanBoard {
    pub fn new(title: impl Into<SharedString>, columns: Vec<Column>) -> Self {
        Self {
            title: title.into(),
            columns,
        }
    }
    pub fn columns(&self) -> &[Column] {
        &self.columns
    }
    /// Append the host's newly composed card, reporting the actual addition. False if the column
    /// disappeared or the id already exists; the input is not partially applied.
    pub fn append_card(&mut self, column: u64, card: Card, cx: &mut Context<Self>) -> bool {
        if self
            .columns
            .iter()
            .any(|column| column.cards.iter().any(|item| item.id == card.id))
        {
            return false;
        }
        let Some(target) = self.columns.iter_mut().find(|item| item.id == column) else {
            return false;
        };
        let id = card.id;
        target.cards.push(card);
        cx.emit(BoardEvent::Added { card: id, column });
        cx.notify();
        true
    }
    fn apply_move(&mut self, card: u64, to: u64, index: usize, cx: &mut Context<Self>) {
        if let Some(change) = move_card(&mut self.columns, card, to, index) {
            cx.emit(BoardEvent::Moved(change));
            cx.notify();
        }
    }
    fn card(
        &self,
        card: &Card,
        index: usize,
        column: &Column,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let view = cx.entity().downgrade();
        let id = card.id;
        let column_id = column.id;
        let menu = Button::new(("move-card", id))
            .ghost()
            .xsmall()
            .label("Move")
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, cx| {
                let Some(board) = view.upgrade() else {
                    return menu;
                };
                let columns = &board.read(cx).columns;
                let length = columns
                    .iter()
                    .find(|column| column.id == column_id)
                    .map_or(0, |column| column.cards.len());
                for (label, position, disabled) in [
                    ("Move up", index.saturating_sub(1), index == 0),
                    ("Move down", index + 1, index + 1 >= length),
                ] {
                    let view = view.clone();
                    menu = menu.item(PopupMenuItem::new(label).disabled(disabled).on_click(
                        move |_, _, cx| {
                            view.update(cx, |this, cx| {
                                this.apply_move(id, column_id, position, cx)
                            })
                            .ok();
                        },
                    ));
                }
                menu = menu.separator();
                for target in columns.iter().filter(|column| column.id != column_id) {
                    let to = target.id;
                    let view = view.clone();
                    menu = menu.item(
                        PopupMenuItem::new(format!("Move to {}", target.title)).on_click(
                            move |_, _, cx| {
                                view.update(cx, |this, cx| this.apply_move(id, to, usize::MAX, cx))
                                    .ok();
                            },
                        ),
                    );
                }
                menu
            });
        v_flex()
            .flex_shrink_0()
            .gap_3()
            .p_3()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .child(card.title.clone()),
            )
            .when(!card.tags.is_empty(), |row| {
                row.child(
                    h_flex().flex_wrap().gap_1().children(
                        card.tags
                            .iter()
                            .map(|tag| Tag::secondary().xsmall().child(tag.clone())),
                    ),
                )
            })
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(card.assignee.clone().unwrap_or_else(|| "Unassigned".into())),
                    )
                    .child(menu),
            )
    }
}
impl Render for KanbanBoard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .size_full()
            .gap_5()
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.title.clone()),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child("Move work forward · limits are a signal, not a lock"),
                    ),
            )
            .child(
                h_flex()
                    .id("board-columns")
                    .items_start()
                    .flex_1()
                    .min_h_0()
                    .gap_4()
                    .overflow_x_scroll()
                    .children(self.columns.iter().enumerate().map(|(ix, column)| {
                        let id = column.id;
                        let over = over_limit(column);
                        let count = column.limit.map_or_else(
                            || column.cards.len().to_string(),
                            |limit| format!("{} / {}", column.cards.len(), limit),
                        );
                        v_flex()
                            .w(px(COLUMN_WIDTH))
                            .flex_shrink_0()
                            .h_full()
                            .gap_3()
                            .child(
                                h_flex()
                                    .justify_between()
                                    .child(
                                        div()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(column.title.clone()),
                                    )
                                    .child(Tag::secondary().small().child(count)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(if over { cx.theme().danger } else { muted })
                                    .child(if over {
                                        "Over WIP limit"
                                    } else if column.limit.is_some() {
                                        "Within WIP limit"
                                    } else {
                                        "No WIP limit"
                                    }),
                            )
                            .child(
                                // A visible scrollbar: a card moved into a full column lands
                                // below the fold, and the bar is what says there is more. One
                                // call site makes every column's scroll area, so each needs its
                                // own id or they would share one scroll position.
                                v_flex()
                                    .id(("column-cards", ix))
                                    .flex_1()
                                    .min_h_0()
                                    .gap_3()
                                    .children(
                                        column.cards.iter().enumerate().map(|(index, card)| {
                                            self.card(card, index, column, cx)
                                        }),
                                    )
                                    .overflow_y_scrollbar()
                                    .id(("column-scroll", ix)),
                            )
                            .child(
                                Button::new(("add-card", ix))
                                    .ghost()
                                    .small()
                                    .icon(IconName::Plus)
                                    .label("Add card")
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.emit(BoardEvent::AddRequested(id))
                                    })),
                            )
                    })),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Card, CardMove, Column, move_card, over_limit};
    fn board() -> Vec<Column> {
        vec![
            Column {
                id: 1,
                title: "A".into(),
                limit: Some(2),
                cards: (1..=3)
                    .map(|id| Card {
                        id,
                        title: id.to_string().into(),
                        tags: vec![],
                        assignee: None,
                    })
                    .collect(),
            },
            Column {
                id: 2,
                title: "B".into(),
                limit: Some(0),
                cards: vec![],
            },
        ]
    }
    fn ids(column: &Column) -> Vec<u64> {
        column.cards.iter().map(|card| card.id).collect()
    }
    #[test]
    fn cross_column_move_preserves_others_and_appends() {
        let mut columns = board();
        assert_eq!(
            move_card(&mut columns, 2, 2, usize::MAX),
            Some(CardMove {
                card: 2,
                from: 1,
                to: 2,
                index: 0
            })
        );
        assert_eq!(ids(&columns[0]), [1, 3]);
        assert_eq!(ids(&columns[1]), [2]);
        move_card(&mut columns, 3, 2, 0);
        assert_eq!(ids(&columns[1]), [3, 2]);
    }
    #[test]
    fn within_column_indices_are_final_positions_in_both_directions() {
        let mut columns = board();
        move_card(&mut columns, 1, 1, 2);
        assert_eq!(ids(&columns[0]), [2, 3, 1]);
        move_card(&mut columns, 1, 1, 0);
        assert_eq!(ids(&columns[0]), [1, 2, 3]);
        assert!(move_card(&mut columns, 3, 1, usize::MAX).is_none());
    }
    #[test]
    fn invalid_moves_are_atomic_and_limits_are_advisory() {
        let mut columns = board();
        let before = columns.clone();
        assert!(move_card(&mut columns, 1, 99, 0).is_none());
        assert_eq!(columns, before);
        assert!(move_card(&mut columns, 99, 2, 0).is_none());
        assert_eq!(columns, before);
        assert!(over_limit(&columns[0]));
        assert!(!over_limit(&columns[1]));
        move_card(&mut columns, 1, 2, 0);
        assert!(!over_limit(&columns[0]));
        assert!(over_limit(&columns[1]));
        columns[1].limit = None;
        assert!(!over_limit(&columns[1]));
    }
}
