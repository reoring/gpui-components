//! The `live-table` template alone in a 1,560 px window: the pods of
//! `live-table-pods-beside-panel` with room to spare. Name, the primary column, takes the spare
//! width up to its longest name; Namespace beside it is quiet (muted); Restarts reads as a count
//! without a dot, coloured when it is high, with a muted note of when the last restart was; Age
//! keeps the table's inset from the edge, and the width the columns do not need stays empty
//! after Age instead of stretching them. Every row's line runs between the insets; the selected
//! row's fill runs edge to edge.

use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject};
use gc_templates::live_table::{EmptyState, LiveTable};
use std::rc::Rc;

use super::live_table_pods_beside_panel::{Pods, columns, id};

/// The failing ingress controller, selected as after a click.
const SELECTED: usize = 6;

struct PodsWide {
    table: Entity<LiveTable>,
}

impl Render for PodsWide {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(self.table.clone())
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let table = cx.new(|cx| {
            LiveTable::new(
                "Pods",
                columns(),
                Rc::new(Pods::new()),
                EmptyState::Arriving,
                window,
                cx,
            )
        });
        table.update(cx, |table, cx| table.select(Some(id(SELECTED)), cx));
        PodsWide { table }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "live-table-pods-wide",
        title: "Live table, pods in a wide window",
        subject: Subject::Template("live-table"),
        size: (1560, 640),
        source: include_str!("live_table_pods_wide.rs"),
        build,
    }
}
