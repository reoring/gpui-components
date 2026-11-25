//! The Kit's `Pagination`: numbered pages with previous and next, the compact form with arrows
//! only, a long range that folds hidden pages into an ellipsis menu, the small size, and the
//! disabled state. `Pagination` holds no page of its own: each live row keeps its page in the
//! showcase and answers `on_click` with the page asked for.

use gc_showcase::gpui_kit::component::pagination::Pagination;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

/// The live rows: `(label, total pages)`. Their current pages live in `PaginationStates::pages`.
const ROWS: [(&str, usize); 4] = [
    ("Default", 10),
    ("Compact", 10),
    ("Many pages", 50),
    ("Small", 10),
];

struct PaginationStates {
    pages: [usize; ROWS.len()],
}

/// One labelled row: the label in a fixed column, the pagination, then where it stands.
fn row(label: &'static str, pagination: Pagination, status: String, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    h_flex()
        .gap_4()
        .child(
            div()
                .w_24()
                .flex_none()
                .text_sm()
                .text_color(muted)
                .child(label),
        )
        .child(div().flex_1().child(pagination))
        .child(
            div()
                .w_32()
                .flex_none()
                .text_sm()
                .text_color(muted)
                .child(status),
        )
}

impl Render for PaginationStates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let live = ROWS.iter().enumerate().map(|(ix, &(label, total))| {
            let page = self.pages[ix];
            let pagination = Pagination::new(("pagination", ix))
                .current_page(page)
                .total_pages(total)
                .on_click(cx.listener(move |this, page: &usize, _, cx| {
                    this.pages[ix] = *page;
                    cx.notify();
                }));
            let pagination = match label {
                "Compact" => pagination.compact(),
                "Small" => pagination.small(),
                _ => pagination,
            };
            row(label, pagination, format!("Page {page} of {total}"), cx)
        });

        stage(cx).child(
            v_flex()
                .gap_3()
                .children(live.collect::<Vec<_>>())
                .child(row(
                    "Disabled",
                    Pagination::new("pagination-disabled")
                        .current_page(3)
                        .total_pages(10)
                        .disabled(true),
                    "Page 3 of 10".into(),
                    cx,
                )),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| PaginationStates {
        pages: [1, 4, 24, 2],
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "pagination-states",
        title: "Pagination states",
        subject: Subject::Component("Pagination"),
        size: (780, 312),
        source: include_str!("pagination_states.rs"),
        build,
    }
}
