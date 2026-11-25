//! The same 48 records opened on the query "atlas" with three rows selected, one of them outside
//! the results: the summary counts it, the table hides it, and clearing the query shows it again.
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Window,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::data_table_page::{DataTablePage, Row, Status, TableOptions};

struct Demo {
    page: Entity<DataTablePage>,
}
impl Render for Demo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(self.page.clone())
    }
}
fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let names = [
        "Atlas",
        "Beacon",
        "Canvas",
        "Delta",
        "Ember",
        "Fieldwork",
        "Grove",
        "Harbor",
        "Index",
        "Juniper",
        "Keystone",
        "Lumen",
    ];
    let owners = [
        "Ada Lovelace",
        "Grace Hopper",
        "Alan Turing",
        "Katherine Johnson",
    ];
    let rows = (0..48)
        .map(|ix| Row {
            id: ix + 1,
            name: format!("{} {:02}", names[ix as usize % names.len()], ix / 12 + 1).into(),
            owner: owners[ix as usize % owners.len()].into(),
            records: 120 + (ix * 137) % 4800,
            status: [Status::Active, Status::Paused, Status::Archived][ix as usize % 3],
            date: format!("2026-11-{:02}", 1 + ix % 24).into(),
        })
        .collect();
    let options = TableOptions {
        query: "atlas".into(),
        selected: [1, 2, 13].into(),
        ..TableOptions::default()
    };
    cx.new(|cx| Demo {
        page: cx.new(|cx| DataTablePage::new(rows, options, window, cx)),
    })
    .into()
}
pub fn showcase() -> Showcase {
    Showcase {
        id: "data-table-page-filtered",
        title: "Data table page, filtered and selected",
        subject: Subject::Template("data-table-page"),
        size: (1040, 530),
        source: include_str!("data_table_page_filtered.rs"),
        build,
    }
}
