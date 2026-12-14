//! The `backlink-list` block for the note `Project Atlas`, 272 px wide as the related-information
//! column of a notes window: the notes that link to it, one row per source with its folder and
//! two lines around the reference, highlighted. One source links twice and is listed once; a
//! long excerpt is cut around its reference; a Japanese one is cut by width; one excerpt is still
//! loading; and one source the reader may not open keeps its name with `Access denied`.
//!
//! Pressing a row (or Enter on the cursor) answers on the line under the list with the source it
//! would open, and the example marks that row as the one the person came from.

use std::ops::Range;

use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, px,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::backlink_list::{Backlink, BacklinkList, BacklinkListEvent, Excerpt};

/// The width of the related-information column.
const COLUMN_WIDTH: u32 = 272;
/// What the sources refer to.
const TARGET: &str = "Project Atlas";

/// The byte range of the first `needle` in `text`, as the application would resolve it.
fn find(text: &str, needle: &str) -> Option<Range<usize>> {
    text.find(needle).map(|start| start..start + needle.len())
}

fn backlink(key: &str, title: &str, path: &str, text: &'static str) -> Backlink {
    Backlink {
        key: SharedString::from(key.to_owned()),
        title: SharedString::from(title.to_owned()),
        path: SharedString::from(path.to_owned()),
        excerpt: Excerpt::Text {
            text: text.into(),
            highlight: find(text, TARGET),
        },
    }
}

fn backlinks() -> Vec<Backlink> {
    vec![
        backlink(
            "onboarding-flow",
            "Onboarding Flow",
            "Projects",
            "Three screens, one decision each.\nPart of Project Atlas.",
        ),
        backlink(
            "q1-roadmap",
            "Q1 Roadmap",
            "Projects",
            "Project Atlas beta with design partners",
        ),
        backlink(
            "interview-synthesis",
            "Interview Synthesis",
            "Research",
            "Goals for Project Atlas",
        ),
        backlink(
            "design-sync-dec-14",
            "Design Sync · Dec 14",
            "Meetings",
            "We went through every open question about the invite sheet, the empty states and \
             the copy of the first screen, and then agreed that Project Atlas ships to the \
             design partners first, with the reports following in January once the numbers are \
             in.",
        ),
        backlink(
            "weekly-notes-ja",
            "週次メモ · 12月",
            "Meetings",
            "週次の定例では、オンボーディングの各画面を一つずつ確認し、最後に Project Atlas \
             の公開範囲と招待シートの文言について長く議論した。次回までに残りの課題を整理する。",
        ),
        // The same source again, from its second link: still one row.
        backlink(
            "onboarding-flow",
            "Onboarding Flow",
            "Projects",
            "Screens for Project Atlas",
        ),
        Backlink {
            key: "color-tokens".into(),
            title: "Color Tokens".into(),
            path: "Design System".into(),
            excerpt: Excerpt::Loading,
        },
        Backlink {
            key: "recovery-keys".into(),
            title: "Recovery Keys".into(),
            path: "Research".into(),
            excerpt: Excerpt::Unavailable("Access denied".into()),
        },
    ]
}

struct BacklinkListDemo {
    list: Entity<BacklinkList>,
    last: Option<SharedString>,
    _events: Subscription,
}

impl BacklinkListDemo {
    fn new(cx: &mut Context<Self>) -> Self {
        let list = cx.new(|cx| BacklinkList::new(backlinks(), cx));
        let _events = cx.subscribe(&list, |this, list, event: &BacklinkListEvent, cx| {
            let BacklinkListEvent::Open(key) = event;
            let title = backlinks()
                .into_iter()
                .find(|backlink| backlink.key == *key)
                .map(|backlink| backlink.title)
                .unwrap_or_default();
            this.last = Some(format!("Open {title}").into());
            list.update(cx, |list, cx| list.set_selected(Some(key.clone()), cx));
            cx.notify();
        });
        Self {
            list,
            last: None,
            _events,
        }
    }
}

impl Render for BacklinkListDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let last = self.last.clone().unwrap_or_default();
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_2()
                .child(
                    div()
                        .w(px(COLUMN_WIDTH as f32))
                        .flex_1()
                        .min_h_0()
                        .bg(theme.group_box)
                        .border_1()
                        .border_color(theme.border)
                        .overflow_hidden()
                        .child(self.list.clone()),
                )
                .child(
                    div()
                        .id("backlink-list-last")
                        .accessibility_id("backlink-list.last")
                        .role(Role::Status)
                        .aria_label(last.clone())
                        .h_4()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .truncate()
                        .child(last),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(BacklinkListDemo::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "backlink-list",
        title: "Backlink list",
        subject: Subject::Template("backlink-list"),
        // The column, its frame, and the stage's padding on both sides.
        size: (COLUMN_WIDTH + 2 + 48, 640),
        source: include_str!("backlink_list.rs"),
        build,
    }
}
