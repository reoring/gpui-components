//! The `master-detail` template before anything is selected: the list with its unread rows and
//! the detail pane's "Nothing selected" state. Clicking a row opens it; this example's body
//! view shows the row's subject.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::master_detail::{DetailAction, Item, MasterDetail, MasterDetailEvent};

/// Id, title, subtitle, meta, unread.
const FILES: [(&str, &str, &str, &str, bool); 6] = [
    (
        "f1",
        "Design review",
        "Figures for the April release",
        "12 files",
        true,
    ),
    (
        "f2",
        "Invoices 2026",
        "Paid and open invoices",
        "48 files",
        true,
    ),
    (
        "f3",
        "Onboarding",
        "Guides for new team members",
        "7 files",
        false,
    ),
    (
        "f4",
        "Brand assets",
        "Logos, colours and type",
        "23 files",
        false,
    ),
    (
        "f5",
        "Research",
        "Interviews and survey results",
        "16 files",
        false,
    ),
    (
        "f6",
        "Archive",
        "Projects closed before 2025",
        "310 files",
        false,
    ),
];

/// The application's view of a folder: here only its description.
struct FolderBody {
    text: SharedString,
}

impl Render for FolderBody {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .p_4()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(self.text.clone())
    }
}

struct MasterDetailEmptyDemo {
    page: Entity<MasterDetail>,
    _events: Subscription,
}

impl MasterDetailEmptyDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let items = FILES
            .iter()
            .map(|&(id, title, subtitle, meta, unread)| Item {
                id: id.into(),
                title: title.into(),
                subtitle: subtitle.into(),
                meta: meta.into(),
                unread,
            })
            .collect();
        let actions = vec![DetailAction {
            id: "share".into(),
            icon: IconName::Share2,
            tooltip: "Share".into(),
        }];
        let page = cx.new(|cx| MasterDetail::new(items, actions, window, cx));
        let _events = cx.subscribe(&page, |_, page, event: &MasterDetailEvent, cx| {
            if let MasterDetailEvent::Selected(id) = event {
                let text = FILES
                    .iter()
                    .find(|f| f.0 == id.as_ref())
                    .map_or("", |f| f.2);
                let body = cx.new(|_| FolderBody { text: text.into() }).into();
                page.update(cx, |page, cx| page.set_body(body, cx));
            }
        });
        Self { page, _events }
    }
}

impl Render for MasterDetailEmptyDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx).child(
            div()
                .size_full()
                .border_1()
                .border_color(theme.border)
                .rounded(theme.radius_lg)
                .overflow_hidden()
                .child(self.page.clone()),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| MasterDetailEmptyDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "master-detail-empty",
        title: "Master-detail page, nothing selected",
        subject: Subject::Template("master-detail"),
        size: (960, 520),
        source: include_str!("master_detail_empty.rs"),
        build,
    }
}
