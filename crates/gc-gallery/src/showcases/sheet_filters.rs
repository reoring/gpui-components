//! A Kit `Sheet` sliding in from the right over a plain page, opened once the window has its
//! `Root` (`window.defer`). Its checkboxes live in their own entity, made before the sheet opens,
//! and the page follows them: the list behind the sheet filters as you tick. Done, the close
//! button, Escape or a click on the dimmed page close the sheet; Filters opens it again.

use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::checkbox::Checkbox;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, IconName, Sizable as _, WindowExt as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement as _,
    Render, Styled as _, Window, div, px,
};
use gc_showcase::{Showcase, Subject, stage};

/// (title, owner is me, archived) of each document on the page.
const DOCUMENTS: [(&str, bool, bool); 5] = [
    ("Roadmap 2027", true, false),
    ("Hiring plan", false, false),
    ("Launch checklist", true, false),
    ("Old pricing", false, true),
    ("Retro notes, Q1", true, true),
];

/// The sheet's body: the filters, as their own entity so the page and the sheet share them.
struct Filters {
    only_mine: bool,
    show_archived: bool,
}

impl Filters {
    fn shows(&self, mine: bool, archived: bool) -> bool {
        (mine || !self.only_mine) && (!archived || self.show_archived)
    }
}

impl Render for Filters {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap_3()
            .child(
                Checkbox::new("only-mine")
                    .label("Only my documents")
                    .checked(self.only_mine)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.only_mine = *checked;
                        cx.notify();
                    })),
            )
            .child(
                Checkbox::new("show-archived")
                    .label("Show archived")
                    .checked(self.show_archived)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.show_archived = *checked;
                        cx.notify();
                    })),
            )
    }
}

struct SheetFilters {
    filters: Entity<Filters>,
}

impl SheetFilters {
    fn open_filters(&self, window: &mut Window, cx: &mut App) {
        let filters = self.filters.clone();
        window.open_sheet(cx, move |sheet, _, _| {
            sheet
                .size(px(280.))
                .title("Filters")
                .child(filters.clone())
                .footer(
                    h_flex().w_full().justify_end().child(
                        Button::new("done")
                            .primary()
                            .small()
                            .label("Done")
                            .on_click(|_, window, cx| window.close_sheet(cx)),
                    ),
                )
        });
    }
}

impl Render for SheetFilters {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let filters = self.filters.read(cx);
        let shown: Vec<_> = DOCUMENTS
            .iter()
            .filter(|(_, mine, archived)| filters.shows(*mine, *archived))
            .collect();
        let muted = cx.theme().muted_foreground;
        stage(cx).child(
            v_flex()
                .gap_3()
                .child(
                    h_flex()
                        .justify_between()
                        .child(
                            div()
                                .text_xl()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Documents"),
                        )
                        .child(
                            Button::new("filters")
                                .outline()
                                .small()
                                .icon(IconName::Settings2)
                                .label("Filters")
                                .on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.open_filters(window, cx)
                                    }),
                                ),
                        ),
                )
                .child(div().text_sm().text_color(muted).child(format!(
                    "{} of {} shown",
                    shown.len(),
                    DOCUMENTS.len()
                )))
                .children(shown.into_iter().map(|(title, _, archived)| {
                    h_flex()
                        .gap_2()
                        .py_1()
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .child(IconName::FileText)
                        .child(*title)
                        .children(
                            archived.then(|| div().text_xs().text_color(muted).child("archived")),
                        )
                })),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let filters = cx.new(|_| Filters {
        only_mine: false,
        show_archived: false,
    });
    let view = cx.new(|cx| {
        cx.observe(&filters, |_, _, cx| cx.notify()).detach();
        SheetFilters { filters }
    });
    // The Kit's Root wraps the view after `build`: open the sheet once it does.
    let page = view.downgrade();
    window.defer(cx, move |window, cx| {
        page.update(cx, |page, cx| page.open_filters(window, cx))
            .ok();
    });
    view.into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "sheet-filters",
        title: "Sheet over a page",
        subject: Subject::Component("Sheet"),
        size: (720, 400),
        source: include_str!("sheet_filters.rs"),
        build,
    }
}
