//! Kanban board: ordered cards, explicit move menus and advisory work-in-progress limits.
//!
//! The title leads, with a line under it that counts the cards and names how many columns are
//! over their limit. Each column is a lane on a quieter surface: its title and a count that turns
//! to the danger colour, with "Over limit" and a warning icon under it, once the column holds more
//! cards than its limit (colour is never the only sign). A column without cards says so in place
//! of the cards, so an empty lane is not mistaken for one still loading. Cards lead with their
//! title; tags, then the assignee's initials (only when there is one) and the Move button follow.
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
//! The words are constants: `MOVE`, `ADD_CARD`, `OVER_LIMIT`, `EMPTY_COLUMN`; the summary is
//! [`board_summary`]; sizes are `COLUMN_WIDTH` and `ASSIGNEE_SIZE`.
//!
//! # Keys
//! Tab to a card's Move button; Enter opens the Kit menu, arrow keys choose, Enter applies.
//! Move up/down reorder within a column. Move to another column appends to that column. When
//! the columns are wider than the board they scroll sideways, with a scrollbar under them.
//! Every Move and Add card button is named after its card or column, so a screen reader can tell
//! them apart; columns are lists of cards named after the column.

use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tag::Tag;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, EventEmitter, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, Role, SharedString, Styled as _, Window, div, px,
};

const COLUMN_WIDTH: f32 = 248.;
/// The round tile of an assignee's initials.
const ASSIGNEE_SIZE: f32 = 24.;
const MOVE: &str = "Move";
const ADD_CARD: &str = "Add card";
const OVER_LIMIT: &str = "Over limit";
const EMPTY_COLUMN: &str = "No cards";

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

/// `count` of a noun: `"1 card"`, `"3 cards"`.
fn counted(count: usize, one: &str, many: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        count => format!("{count} {many}"),
    }
}

/// The line under the board's title: `"8 cards in 4 columns"`, followed by
/// `" · 1 over its limit"` or `" · 2 over their limits"` when columns are over.
pub fn board_summary(columns: &[Column]) -> SharedString {
    let cards = columns.iter().map(|column| column.cards.len()).sum();
    let mut summary = format!(
        "{} in {}",
        counted(cards, "card", "cards"),
        counted(columns.len(), "column", "columns")
    );
    match columns.iter().filter(|column| over_limit(column)).count() {
        0 => {}
        1 => summary.push_str(" · 1 over its limit"),
        over => summary.push_str(&format!(" · {over} over their limits")),
    }
    summary.into()
}

/// What a column's heading is announced as: `"Review: 2 cards of 3"`,
/// `"In progress: 3 cards, over its limit of 2"`, `"Done: 1 card"`.
fn column_label(column: &Column) -> SharedString {
    let cards = counted(column.cards.len(), "card", "cards");
    match column.limit {
        Some(limit) if over_limit(column) => {
            format!("{}: {cards}, over its limit of {limit}", column.title)
        }
        Some(limit) => format!("{}: {cards} of {limit}", column.title),
        None => format!("{}: {cards}", column.title),
    }
    .into()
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
        let theme = cx.theme();
        let view = cx.entity().downgrade();
        let id = card.id;
        let column_id = column.id;
        let menu = Button::new(("move-card", id))
            .ghost()
            .xsmall()
            .label(MOVE)
            .accessibility_label(format!("{MOVE} {}", card.title))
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
        let assignee = card.assignee.clone().map(|initials| {
            h_flex()
                .id(("card-assignee", id))
                .role(Role::Label)
                .aria_label(format!("Assigned to {initials}"))
                .size(px(ASSIGNEE_SIZE))
                .flex_shrink_0()
                .justify_center()
                .rounded_full()
                .bg(theme.muted)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.muted_foreground)
                .child(initials)
        });
        v_flex()
            .id(("card", id))
            .role(Role::ListItem)
            .aria_label(card.title.clone())
            .flex_shrink_0()
            .gap_2()
            .p_3()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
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
                    .gap_2()
                    .children(assignee)
                    .child(div().flex_1())
                    .child(menu),
            )
    }

    fn column(&self, ix: usize, column: &Column, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let id = column.id;
        let over = over_limit(column);
        let count_text = column.limit.map_or_else(
            || column.cards.len().to_string(),
            |limit| format!("{} / {}", column.cards.len(), limit),
        );
        let count = if over {
            Tag::danger()
        } else {
            Tag::secondary()
        };
        v_flex()
            .w(px(COLUMN_WIDTH))
            .flex_shrink_0()
            .h_full()
            .gap_2()
            .p_2()
            .rounded(theme.radius_lg)
            .bg(theme.group_box)
            .child(
                h_flex()
                    .id(("column-heading", ix))
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label(column_label(column))
                    .px_1()
                    .pt_1()
                    .gap_2()
                    .justify_between()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(column.title.clone()),
                    )
                    .child(count.small().child(count_text)),
            )
            .when(over, |lane| {
                lane.child(
                    h_flex()
                        .px_1()
                        .gap_1()
                        .text_xs()
                        .text_color(theme.danger)
                        .child(Icon::new(IconName::TriangleAlert).xsmall())
                        .child(OVER_LIMIT),
                )
            })
            .child(
                // A visible scrollbar: a card moved into a full column lands below the fold, and
                // the bar is what says there is more. One call site makes every column's scroll
                // area, so each needs its own id or they would share one scroll position.
                v_flex()
                    .id(("column-cards", ix))
                    .role(Role::List)
                    .aria_label(column.title.clone())
                    .flex_1()
                    .min_h_0()
                    .gap_2()
                    .when(column.cards.is_empty(), |cards| {
                        cards.child(
                            div()
                                .py_6()
                                .px_3()
                                .rounded(theme.radius)
                                .border_1()
                                .border_dashed()
                                .border_color(theme.border)
                                .text_center()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(EMPTY_COLUMN),
                        )
                    })
                    .children(
                        column
                            .cards
                            .iter()
                            .enumerate()
                            .map(|(index, card)| self.card(card, index, column, cx)),
                    )
                    .overflow_y_scrollbar()
                    .id(("column-scroll", ix)),
            )
            .child(
                Button::new(("add-card", ix))
                    .ghost()
                    .small()
                    .icon(IconName::Plus)
                    .label(ADD_CARD)
                    .accessibility_label(format!("{ADD_CARD} to {}", column.title))
                    .on_click(
                        cx.listener(move |_, _, _, cx| cx.emit(BoardEvent::AddRequested(id))),
                    ),
            )
    }
}
impl Render for KanbanBoard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let summary = board_summary(&self.columns);
        v_flex()
            .size_full()
            .gap_4()
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .id("board-title")
                            .role(Role::Heading)
                            .aria_level(1)
                            .aria_label(self.title.clone())
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.title.clone()),
                    )
                    .child(
                        div()
                            .id("board-summary")
                            .role(Role::Status)
                            .aria_label(summary.clone())
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(summary),
                    ),
            )
            .child(
                // Room under the columns for the sideways scrollbar.
                h_flex()
                    .id("board-columns")
                    .items_start()
                    .flex_1()
                    .min_h_0()
                    .gap_3()
                    .pb_3()
                    .children(
                        self.columns
                            .iter()
                            .enumerate()
                            .map(|(ix, column)| self.column(ix, column, cx)),
                    )
                    .overflow_x_scrollbar(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{Card, CardMove, Column, board_summary, column_label, move_card, over_limit};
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
    #[test]
    fn the_summary_counts_cards_and_columns_over_their_limits() {
        let mut columns = board();
        assert_eq!(
            board_summary(&columns).as_ref(),
            "3 cards in 2 columns · 1 over its limit"
        );
        move_card(&mut columns, 1, 2, 0);
        assert_eq!(
            board_summary(&columns).as_ref(),
            "3 cards in 2 columns · 1 over its limit"
        );
        columns[0].limit = Some(1);
        assert_eq!(
            board_summary(&columns).as_ref(),
            "3 cards in 2 columns · 2 over their limits"
        );
        assert_eq!(
            board_summary(&columns[1..]).as_ref(),
            "1 card in 1 column · 1 over its limit"
        );
        assert_eq!(board_summary(&[]).as_ref(), "0 cards in 0 columns");
    }
    #[test]
    fn a_column_is_announced_with_its_count_and_limit() {
        let mut columns = board();
        assert_eq!(
            column_label(&columns[0]).as_ref(),
            "A: 3 cards, over its limit of 2"
        );
        assert_eq!(column_label(&columns[1]).as_ref(), "B: 0 cards of 0");
        columns[1].limit = None;
        assert_eq!(column_label(&columns[1]).as_ref(), "B: 0 cards");
    }
}
