//! The Kit's `List`: a virtualized, keyboard-driven list over a `ListDelegate` and its
//! `ListState`. Two sections with headers and a `Separator` between them (the section footer),
//! rows built from `ListItem`, and one row selected. Click a row, or move with the arrow keys and
//! press Enter, to open it: the line above follows the delegate's selection and confirmation.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::list::{List, ListDelegate, ListItem, ListState};
use gc_showcase::gpui_kit::component::separator::Separator;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Icon, IndexPath, Sizable as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

/// `(section title, [(note, detail)])`.
const SECTIONS: [(&str, &[(&str, &str)]); 2] = [
    (
        "Pinned",
        &[
            ("Roadmap", "Edited today"),
            ("Release checklist", "Edited yesterday"),
        ],
    ),
    (
        "Recent",
        &[
            ("Meeting notes", "Mon"),
            ("Design review", "Sun"),
            ("Reading list", "Sat"),
            ("Bug triage", "Fri"),
            ("Ideas", "Thu"),
            ("Travel plans", "Wed"),
        ],
    ),
];

struct Notes {
    selected: Option<IndexPath>,
    opened: Option<IndexPath>,
}

fn note(ix: IndexPath) -> &'static str {
    SECTIONS[ix.section].1[ix.row].0
}

impl ListDelegate for Notes {
    type Item = ListItem;

    fn sections_count(&self, _: &App) -> usize {
        SECTIONS.len()
    }

    fn items_count(&self, section: usize, _: &App) -> usize {
        SECTIONS[section].1.len()
    }

    fn render_section_header(
        &mut self,
        section: usize,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<impl IntoElement> {
        Some(
            div()
                .px_3()
                .pt_2()
                .pb_1()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(SECTIONS[section].0),
        )
    }

    /// Every section reserves the footer's height; only those before another section draw it.
    fn render_section_footer(
        &mut self,
        section: usize,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) -> Option<impl IntoElement> {
        (section + 1 < SECTIONS.len()).then(|| div().px_3().py_1().child(Separator::horizontal()))
    }

    fn render_item(
        &mut self,
        ix: IndexPath,
        _: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<ListItem> {
        let (title, detail) = SECTIONS.get(ix.section)?.1.get(ix.row)?;
        let icon = if ix.section == 0 {
            IconName::Pin
        } else {
            IconName::FileText
        };
        Some(
            ListItem::new(ix.row).child(
                h_flex()
                    .gap_2()
                    .child(
                        Icon::new(icon)
                            .small()
                            .text_color(cx.theme().muted_foreground),
                    )
                    .child(div().flex_1().text_sm().child(*title))
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(*detail),
                    ),
            ),
        )
    }

    fn set_selected_index(
        &mut self,
        ix: Option<IndexPath>,
        _: &mut Window,
        _: &mut Context<ListState<Self>>,
    ) {
        self.selected = ix;
    }

    fn confirm(&mut self, _: bool, _: &mut Window, _: &mut Context<ListState<Self>>) {
        self.opened = self.selected;
    }
}

struct ListSections {
    list: Entity<ListState<Notes>>,
    _observe: Subscription,
}

impl Render for ListSections {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let notes = self.list.read(cx).delegate();
        let status = format!(
            "Selected: {} · Opened: {}",
            notes.selected.map_or("none", note),
            notes.opened.map_or("none", note),
        );
        let theme = cx.theme();

        stage(cx).child(
            v_flex()
                .size_full()
                .gap_3()
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(status),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .py_1()
                        .rounded(theme.radius)
                        .border_1()
                        .border_color(theme.border)
                        .child(List::new(&self.list)),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let list = cx.new(|cx| {
            let notes = Notes {
                selected: None,
                opened: None,
            };
            let mut state = ListState::new(notes, window, cx);
            state.set_selected_index(Some(IndexPath::new(1).section(1)), window, cx);
            state
        });
        let _observe = cx.observe(&list, |_, _, cx| cx.notify());
        ListSections { list, _observe }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "list-sections",
        title: "List sections",
        subject: Subject::Component("List"),
        size: (420, 420),
        source: include_str!("list_sections.rs"),
        build,
    }
}
