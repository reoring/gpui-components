//! A five-column release board. Move menus apply changes; Add creates a draft in that column.
//! "In progress" is over its limit, "Blocked" has no cards, and the columns are wider than the
//! board, so they scroll sideways.
use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::kanban_board::{BoardEvent, Card, Column, KanbanBoard};

struct Demo {
    board: Entity<KanbanBoard>,
    status: SharedString,
    next_id: u64,
    _events: Subscription,
}
fn card(
    id: u64,
    title: &'static str,
    tags: &[&'static str],
    assignee: Option<&'static str>,
) -> Card {
    Card {
        id,
        title: title.into(),
        tags: tags.iter().copied().map(Into::into).collect(),
        assignee: assignee.map(Into::into),
    }
}
impl Render for Demo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_4()
                .child(div().flex_1().min_h_0().child(self.board.clone()))
                .child(
                    div()
                        .id("board-status")
                        .role(Role::Status)
                        .aria_label(self.status.clone())
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(self.status.clone()),
                ),
        )
    }
}
fn build(_: &mut Window, cx: &mut App) -> AnyView {
    let columns = vec![
        Column {
            id: 1,
            title: "Backlog".into(),
            limit: None,
            cards: vec![
                card(1, "Collect onboarding feedback", &["Research"], Some("AL")),
                card(2, "Explore keyboard shortcuts", &["Accessibility"], None),
            ],
        },
        Column {
            id: 2,
            title: "In progress".into(),
            limit: Some(2),
            cards: vec![
                card(
                    3,
                    "Build the workspace switcher",
                    &["Design", "Product"],
                    Some("GH"),
                ),
                card(4, "Polish empty states", &["Design"], Some("AL")),
                card(5, "Improve search ranking", &["Engineering"], Some("KT")),
            ],
        },
        Column {
            id: 3,
            title: "Review".into(),
            limit: Some(3),
            cards: vec![
                card(6, "Document the new API", &["Docs"], Some("AT")),
                card(
                    7,
                    "Check dark theme contrast",
                    &["Accessibility"],
                    Some("GH"),
                ),
            ],
        },
        Column {
            id: 5,
            title: "Blocked".into(),
            limit: None,
            cards: Vec::new(),
        },
        Column {
            id: 4,
            title: "Done".into(),
            limit: None,
            cards: vec![card(
                8,
                "Ship notification preferences",
                &["Product"],
                Some("KT"),
            )],
        },
    ];
    cx.new(|cx| {
        let board = cx.new(|_| KanbanBoard::new("Release workspace", columns));
        let _events = cx.subscribe(&board, |this: &mut Demo, board, event: &BoardEvent, cx| {
            // Card and column titles as the board holds them after the change.
            let names = |cx: &App, card: u64, column: u64| {
                let columns = board.read(cx).columns();
                let column = columns.iter().find(|item| item.id == column);
                let card = column
                    .and_then(|column| column.cards.iter().find(|item| item.id == card))
                    .map_or_else(|| "Card".into(), |card| format!("“{}”", card.title));
                (
                    card,
                    column.map_or_else(Default::default, |c| c.title.clone()),
                )
            };
            match event {
                BoardEvent::Moved(change) => {
                    let (card, column) = names(cx, change.card, change.to);
                    this.status =
                        format!("{card} moved to {column}, position {}", change.index + 1).into();
                }
                // The status is written when the card arrives, by `Added`.
                BoardEvent::AddRequested(column) => {
                    let id = this.next_id;
                    this.next_id += 1;
                    board.update(cx, |board, cx| {
                        board.append_card(
                            *column,
                            Card {
                                id,
                                title: format!("Draft task {id}").into(),
                                tags: vec!["Draft".into()],
                                assignee: None,
                            },
                            cx,
                        );
                    });
                }
                BoardEvent::Added { card, column } => {
                    let (card, column) = names(cx, *card, *column);
                    this.status = format!(
                        "{card} added to {column} · a real host would open its card editor"
                    )
                    .into();
                }
            }
            cx.notify();
        });
        Demo {
            board,
            status:
                "Use a card's Move menu to reorder or change columns. Add card creates a draft."
                    .into(),
            next_id: 9,
            _events,
        }
    })
    .into()
}
pub fn showcase() -> Showcase {
    Showcase {
        id: "kanban-board",
        title: "Kanban board",
        subject: Subject::Template("kanban-board"),
        size: (1110, 690),
        source: include_str!("kanban_board.rs"),
        build,
    }
}
