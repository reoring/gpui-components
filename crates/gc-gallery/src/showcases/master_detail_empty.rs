//! The `master-detail` template before anything is selected, framed like a window region: the
//! list with its unread rows and the detail pane's "Nothing selected" state. Under the six
//! folders come 20,000 archived ones, so the list scrolls a long way while each frame draws only
//! the rows in view. Clicking a row, or Tab into the list and the arrow keys, Page Up and Down,
//! Home and End, opens it; this example's body view says how many files the folder holds, and
//! the header's Share action is reported in the corner. Search for `archive 19999` to find one
//! row of the twenty thousand.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::ActiveTheme as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::master_detail::{DetailAction, Item, MasterDetail, MasterDetailEvent};

/// Id, title, subtitle, meta, unread.
type Folder = (&'static str, &'static str, &'static str, &'static str, bool);

/// How many archived folders follow the six above: a list far longer than a window.
const ARCHIVED: usize = 20_000;

static FILES: [Folder; 6] = [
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
    items: Vec<Item>,
    last: Option<SharedString>,
    _events: Subscription,
}

/// The six folders, then the archived ones, numbered from 1.
fn items() -> Vec<Item> {
    let folders = FILES
        .iter()
        .map(|&(id, title, subtitle, meta, unread)| Item {
            id: id.into(),
            title: title.into(),
            subtitle: subtitle.into(),
            meta: meta.into(),
            unread,
        });
    let archived = (1..=ARCHIVED).map(|n| Item {
        id: format!("a{n}").into(),
        title: format!("Archive {n:05}").into(),
        subtitle: "Closed project, read only".into(),
        meta: format!("{} files", n % 97 + 1).into(),
        unread: false,
    });
    folders.chain(archived).collect()
}

fn find<'a>(items: &'a [Item], id: &str) -> Option<&'a Item> {
    items.iter().find(|item| &*item.id == id)
}

impl MasterDetailEmptyDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let items = items();
        let actions = vec![DetailAction {
            id: "share".into(),
            icon: IconName::Share2,
            tooltip: "Share".into(),
        }];
        let page = cx.new(|cx| MasterDetail::new(items.clone(), actions, window, cx));
        let _events = cx.subscribe(&page, |this, page, event: &MasterDetailEvent, cx| {
            match event {
                MasterDetailEvent::Selected(id) => {
                    let text = find(&this.items, id).map_or_else(String::new, |item| {
                        format!("{} holds {}.", item.title, item.meta)
                    });
                    let body = cx.new(|_| FolderBody { text: text.into() }).into();
                    page.update(cx, |page, cx| page.set_body(body, cx));
                    this.last = None;
                }
                MasterDetailEvent::Action { item, .. } => {
                    let title = find(&this.items, item)
                        .map_or_else(SharedString::default, |found| found.title.clone());
                    this.last = Some(format!("Share pressed · “{title}”").into());
                }
            }
            cx.notify();
        });
        Self {
            page,
            items,
            last: None,
            _events,
        }
    }
}

impl Render for MasterDetailEmptyDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        stage(cx)
            .child(
                div()
                    .size_full()
                    .border_1()
                    .border_color(theme.border)
                    .overflow_hidden()
                    .child(self.page.clone()),
            )
            .children(self.last.clone().map(|last| {
                div()
                    .absolute()
                    .top_1()
                    .right_6()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(last)
            }))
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
