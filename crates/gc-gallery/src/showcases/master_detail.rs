//! Usage example of the `master-detail` template, framed like a window region: a mail inbox with
//! one message open. The application answers `Selected` with a body view for the message and marks
//! it read; the header's actions are reported in the corner. Click a message, or Tab into the
//! list and move with Up and Down: the selected row takes the accent fill, and the search keeps
//! the open message while it hides its row.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div, rems,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::master_detail::{DetailAction, Item, MasterDetail, MasterDetailEvent};

/// Id, sender, subject, time, unread, body.
const MESSAGES: [(&str, &str, &str, &str, bool, &str); 7] = [
    (
        "m1",
        "Grace Hopper",
        "Compiler review on Thursday",
        "9:41",
        true,
        "Can we move the compiler review to Thursday afternoon? I'd like Edsger to join, and he is travelling until Wednesday.\n\nI'll bring the benchmark numbers.",
    ),
    (
        "m2",
        "Alan Turing",
        "Lunch on Friday?",
        "9:12",
        true,
        "There is a new place by the river. Friday at noon?",
    ),
    (
        "m3",
        "Ada Lovelace",
        "Notes on the Analytical Engine",
        "Yesterday",
        false,
        "Attached are my notes, including the table for computing Bernoulli numbers. Note G is the interesting one.\n\nLet me know where the explanation is unclear; I would rather fix it before Charles reads it.",
    ),
    (
        "m4",
        "Edsger Dijkstra",
        "Re: goto statements",
        "Yesterday",
        false,
        "I stand by the letter. Structured control flow makes programs easier to reason about.",
    ),
    (
        "m5",
        "Barbara Liskov",
        "Substitution, once more",
        "Mon",
        false,
        "Subtypes must keep the promises of their supertypes. A short example follows in the doc.",
    ),
    (
        "m6",
        "Donald Knuth",
        "Typesetting the second volume",
        "Sun",
        false,
        "The proofs came back and the fonts are still wrong. I may have to write my own system.",
    ),
    (
        "m7",
        "Margaret Hamilton",
        "Priority displays",
        "Sat",
        false,
        "The alarms during the landing were the software doing its job: shedding low-priority work.",
    ),
];

fn items(read: &[&str]) -> Vec<Item> {
    MESSAGES
        .iter()
        .map(|&(id, from, subject, time, unread, _)| Item {
            id: id.into(),
            title: from.into(),
            subtitle: subject.into(),
            meta: time.into(),
            unread: unread && !read.contains(&id),
        })
        .collect()
}

fn actions() -> Vec<DetailAction> {
    [
        ("reply", IconName::Reply, "Reply"),
        ("archive", IconName::Archive, "Archive"),
        ("delete", IconName::Trash, "Delete"),
    ]
    .into_iter()
    .map(|(id, icon, tooltip)| DetailAction {
        id: id.into(),
        icon,
        tooltip: tooltip.into(),
    })
    .collect()
}

/// The application's view of one message: the detail pane's body.
struct MessageBody {
    text: SharedString,
}

impl Render for MessageBody {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .p_4()
            .gap_3()
            .text_sm()
            .line_height(rems(1.5))
            .text_color(cx.theme().foreground)
            .children(self.text.split("\n\n").map(|p| div().child(p.to_owned())))
    }
}

fn body(id: &str, cx: &mut App) -> AnyView {
    let text = MESSAGES.iter().find(|m| m.0 == id).map_or("", |m| m.5);
    cx.new(|_| MessageBody { text: text.into() }).into()
}

struct MasterDetailDemo {
    page: Entity<MasterDetail>,
    read: Vec<&'static str>,
    last: Option<SharedString>,
    _events: Subscription,
}

impl MasterDetailDemo {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let read = vec!["m1"];
        let page = cx.new(|cx| {
            let mut page = MasterDetail::new(items(&read), actions(), window, cx);
            page.select(Some("m1".into()), Some(body("m1", cx)), cx);
            page
        });
        let _events = cx.subscribe(&page, |this, page, event: &MasterDetailEvent, cx| {
            match event {
                MasterDetailEvent::Selected(id) => {
                    if let Some(m) = MESSAGES.iter().find(|m| m.0 == id.as_ref()) {
                        this.read.push(m.0);
                    }
                    let (body, items) = (body(id, cx), items(&this.read));
                    page.update(cx, |page, cx| {
                        page.set_body(body, cx);
                        page.set_items(items, cx);
                    });
                    this.last = None;
                }
                MasterDetailEvent::Action { item, action } => {
                    let label = actions()
                        .into_iter()
                        .find(|candidate| &candidate.id == action)
                        .map_or_else(|| action.clone(), |found| found.tooltip);
                    let subject = MESSAGES
                        .iter()
                        .find(|m| m.0 == item.as_ref())
                        .map_or("", |m| m.2);
                    this.last = Some(format!("{label} pressed · “{subject}”").into())
                }
            }
            cx.notify();
        });
        Self {
            page,
            read,
            last: None,
            _events,
        }
    }
}

impl Render for MasterDetailDemo {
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
    cx.new(|cx| MasterDetailDemo::new(window, cx)).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "master-detail",
        title: "Master-detail page",
        subject: Subject::Template("master-detail"),
        size: (960, 600),
        source: include_str!("master_detail.rs"),
        build,
    }
}
