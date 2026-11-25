//! The Kit's composable `Table`: a `TableHeader`, a `TableBody` of rows, a `TableFooter` with a
//! cell spanning columns, and a `TableCaption`. The parts are stateless; the showcase keeps which
//! rows are checked, tints those rows, and counts them in the caption. Click a row's checkbox, or
//! the header's to check every row.

use gc_showcase::gpui_kit::component::checkbox::Checkbox;
use gc_showcase::gpui_kit::component::table::{
    Table, TableBody, TableCaption, TableCell, TableFooter, TableHead, TableHeader, TableRow,
};
use gc_showcase::gpui_kit::component::tag::Tag;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gc_showcase::gpui_kit::prelude::FluentBuilder as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _,
    Window,
};
use gc_showcase::{Showcase, Subject, stage};

/// `(invoice, status, method, amount in cents)` of each row.
const INVOICES: [(&str, &str, &str, u32); 4] = [
    ("INV-001", "Paid", "Credit card", 25_000),
    ("INV-002", "Pending", "Bank transfer", 15_050),
    ("INV-003", "Unpaid", "PayPal", 35_000),
    ("INV-004", "Paid", "Credit card", 45_000),
];

/// `$1,234.50` from cents; the amounts here stay below a million dollars.
fn money(cents: u32) -> String {
    let dollars = cents / 100;
    let whole = match dollars {
        0..1000 => dollars.to_string(),
        _ => format!("{},{:03}", dollars / 1000, dollars % 1000),
    };
    format!("${whole}.{:02}", cents % 100)
}

fn status_tag(status: &str) -> Tag {
    match status {
        "Paid" => Tag::success(),
        "Pending" => Tag::warning(),
        _ => Tag::danger(),
    }
    .outline()
    .child(status.to_owned())
}

struct TableParts {
    checked: [bool; INVOICES.len()],
}

impl Render for TableParts {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let all = self.checked.iter().all(|c| *c);
        let count = self.checked.iter().filter(|c| **c).count();
        let total: u32 = INVOICES.iter().map(|row| row.3).sum();

        let header = TableHeader::new().child(
            TableRow::new()
                .child(TableCell::new().w_10().min_w_0().child(
                    Checkbox::new("all").checked(all).on_click(cx.listener(
                        |this, checked: &bool, _, cx| {
                            this.checked = [*checked; INVOICES.len()];
                            cx.notify();
                        },
                    )),
                ))
                .child(TableHead::new().child("Invoice"))
                .child(TableHead::new().child("Status"))
                .child(TableHead::new().child("Method"))
                .child(TableHead::new().text_right().child("Amount")),
        );

        let body = TableBody::new().children(INVOICES.iter().enumerate().map(
            |(ix, &(invoice, status, method, amount))| {
                let checked = self.checked[ix];
                TableRow::new()
                    .when(checked, |row| row.bg(theme.table_active))
                    .child(
                        TableCell::new().w_10().min_w_0().child(
                            Checkbox::new(("row", ix))
                                .checked(checked)
                                .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                                    this.checked[ix] = *checked;
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(TableCell::new().font_medium().child(invoice))
                    .child(TableCell::new().child(status_tag(status)))
                    .child(TableCell::new().child(method))
                    .child(TableCell::new().text_right().child(money(amount)))
            },
        ));

        let footer = TableFooter::new().child(
            TableRow::new()
                .child(TableCell::new().w_10().min_w_0())
                .child(TableCell::new().col_span(3).child("Total"))
                .child(TableCell::new().text_right().child(money(total))),
        );

        stage(cx).child(
            Table::new()
                .accessibility_label("Recent invoices")
                .border_1()
                .border_color(theme.border)
                .rounded(theme.radius)
                .child(header)
                .child(body)
                .child(footer)
                .child(TableCaption::new().child(format!(
                    "Recent invoices · {count} of {} selected",
                    INVOICES.len()
                ))),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| TableParts {
        checked: [false, true, false, false],
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "table-parts",
        title: "Table parts",
        subject: Subject::Component("Table"),
        size: (640, 280),
        source: include_str!("table_parts.rs"),
        build,
    }
}
