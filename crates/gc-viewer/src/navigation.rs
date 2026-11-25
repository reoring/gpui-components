//! One list of the navigation column: a panel body of compact rows, one per entry, that reports
//! a click and shows which entry the viewer has selected.

use gc_showcase::gpui_kit::component::list::ListItem;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, h_flex};
use gc_showcase::gpui_kit::{
    ClickEvent, Context, EventEmitter, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};

pub(crate) struct Row {
    /// Index into `Library::entries`.
    pub entry: usize,
    pub title: SharedString,
    /// Muted text at the row's right end.
    pub detail: Option<SharedString>,
}

pub(crate) enum NavigationEvent {
    Select(usize),
}

pub(crate) struct Navigation {
    id: &'static str,
    rows: Vec<Row>,
    /// The selected entry, when it is one of this list's rows.
    selected: Option<usize>,
}

impl EventEmitter<NavigationEvent> for Navigation {}

impl Navigation {
    pub fn new(id: &'static str, rows: Vec<Row>) -> Self {
        Self {
            id,
            rows,
            selected: None,
        }
    }

    /// The viewer selected `entry`; a list without that row shows nothing selected.
    pub fn set_selected(&mut self, entry: usize, cx: &mut Context<Self>) {
        let selected = self
            .rows
            .iter()
            .any(|row| row.entry == entry)
            .then_some(entry);
        if selected != self.selected {
            self.selected = selected;
            cx.notify();
        }
    }
}

impl Render for Navigation {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let rows: Vec<ListItem> = self
            .rows
            .iter()
            .map(|row| {
                let entry = row.entry;
                ListItem::new(("entry", entry))
                    .text_sm()
                    .selected(self.selected == Some(entry))
                    .accessibility_label(row.title.clone())
                    .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(NavigationEvent::Select(entry))
                    }))
                    .child(
                        h_flex()
                            .w_full()
                            .justify_between()
                            .gap_2()
                            .child(div().min_w_0().truncate().child(row.title.clone()))
                            .children(row.detail.clone().map(|detail| {
                                div()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .text_color(muted)
                                    .child(detail)
                            })),
                    )
            })
            .collect();
        div()
            .id(self.id)
            .size_full()
            .overflow_y_scroll()
            .px_1()
            .py_1()
            .children(rows)
    }
}
