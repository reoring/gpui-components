//! The `document-page` template showing one project note, filled the way a notes application
//! fills it: the title, a byline of two people and an agent who edited it, six properties (a
//! status, an owner, a due date and, folded behind `2 more`, reviewers and an area), task
//! progress and a Share action, with Publish disabled because only the owner may publish. The
//! body is this example's own view: a paragraph and four tasks.
//!
//! Checking a task changes the body and the page's progress together (`2/4` becomes `3/4`): the
//! body holds the one task state and the example hands the page the new count. Every event of
//! the page answers on the line under it: a person pressed, an action, the properties shown or
//! folded.

use gc_showcase::gpui_kit::component::checkbox::Checkbox;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, rems,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::document_page::{
    Byline, Document, DocumentPage, DocumentPageEvent, PageAction, Person, Property, PropertyValue,
    TaskProgress, Tone,
};

const TASKS: [&str; 4] = [
    "Synthesize interviews into Interview Synthesis",
    "Draft Onboarding Flow v2 with three screens",
    "Check Color Tokens contrast on the invite sheet",
    "Prep the demo for Design Sync · Dec 14",
];
/// Which of [`TASKS`] start done.
const DONE: [bool; 4] = [true, true, false, false];

fn mina() -> Person {
    Person::new("mina", "Mina Kato")
}

fn jun() -> Person {
    Person::new("jun", "Jun Ito")
}

fn agent() -> Person {
    Person::agent("research-agent", "Research Agent")
}

/// Everyone the page can report, to name them on the line under it.
fn people() -> [Person; 4] {
    [mina(), jun(), agent(), Person::new("sara", "Sara Lind")]
}

fn progress(done: &[bool]) -> TaskProgress {
    TaskProgress {
        label: "Tasks".into(),
        done: done.iter().filter(|done| **done).count(),
        total: done.len(),
    }
}

fn document() -> Document {
    Document {
        title: "Project Atlas".into(),
        byline: Some(Byline {
            people: vec![mina(), jun(), agent()],
            lead: "Edited by".into(),
            when: "2 min ago".into(),
        }),
        notice: None,
        properties: vec![
            Property::new(
                "status",
                "Status",
                PropertyValue::Status {
                    text: "In progress".into(),
                    tone: Tone::Accent,
                },
            ),
            Property::new("owner", "Owner", PropertyValue::People(vec![mina()])),
            Property::new("due", "Due", PropertyValue::Text("Feb 3, 2027".into())),
            // Missing information takes no space: this one is left out.
            Property::new("budget", "Budget", PropertyValue::Text("".into())),
            Property::new(
                "reviewers",
                "Reviewers",
                PropertyValue::People(vec![jun(), Person::new("sara", "Sara Lind")]),
            ),
            Property::new("area", "Area", PropertyValue::Text("Onboarding".into())),
        ],
        progress: Some(progress(&DONE)),
        actions: vec![
            PageAction::new("share", "Share"),
            PageAction::new("publish", "Publish").disabled("Only the owner can publish this note"),
        ],
    }
}

/// The body: what the application would draw from the note's text. It holds the tasks' state.
struct NoteBody {
    done: [bool; 4],
}

impl Render for NoteBody {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tasks = TASKS.iter().enumerate().map(|(ix, task)| {
            Checkbox::new(("task", ix))
                .label(*task)
                .checked(self.done[ix])
                .on_click(cx.listener(move |this, on: &bool, _, cx| {
                    this.done[ix] = *on;
                    cx.notify();
                }))
        });
        v_flex()
            .w_full()
            .gap_2()
            .child(div().child(
                "Rebuild first-run onboarding so a new team reaches its first shared note in \
                 under two minutes. Design owns the flow; the Research Agent keeps the evidence \
                 current.",
            ))
            .child(
                div()
                    .id("this-week")
                    .role(Role::Heading)
                    .aria_level(2)
                    .aria_label("This week")
                    .mt_4()
                    .text_size(rems(1.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("This week"),
            )
            .children(tasks)
    }
}

/// The page in a region, and the line under it saying what the page reported.
struct DocumentPageDemo {
    page: Entity<DocumentPage>,
    last: Option<SharedString>,
    _subscriptions: [Subscription; 2],
}

impl DocumentPageDemo {
    fn new(cx: &mut Context<Self>) -> Self {
        let body = cx.new(|_| NoteBody { done: DONE });
        let page = cx.new(|_| DocumentPage::new(document(), body.clone().into()));
        let events = cx.subscribe(&page, |this, _, event: &DocumentPageEvent, cx| {
            this.last = Some(match event {
                DocumentPageEvent::PersonSelected(key) => {
                    let name = people()
                        .into_iter()
                        .find(|person| person.key == *key)
                        .map(|person| person.name)
                        .unwrap_or_default();
                    format!("Selected {name}").into()
                }
                DocumentPageEvent::Action(id) => format!("Action {id}").into(),
                DocumentPageEvent::PropertiesToggled(true) => "Properties shown".into(),
                DocumentPageEvent::PropertiesToggled(false) => "Properties folded".into(),
            });
            cx.notify();
        });
        // One task state: the body's. The page shows its count.
        let tasks = cx.observe(&body, |this, body, cx| {
            let done = body.read(cx).done;
            this.page
                .update(cx, |page, cx| page.set_progress(Some(progress(&done)), cx));
        });
        Self {
            page,
            last: None,
            _subscriptions: [events, tasks],
        }
    }
}

impl Render for DocumentPageDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let last = self.last.clone().unwrap_or_default();
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .border_1()
                        .border_color(theme.border)
                        .overflow_hidden()
                        .child(self.page.clone()),
                )
                .child(
                    div()
                        .id("document-page-last")
                        .accessibility_id("document-page.last")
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
    cx.new(DocumentPageDemo::new).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "document-page",
        title: "Document page",
        subject: Subject::Template("document-page"),
        size: (760, 640),
        source: include_str!("document_page.rs"),
        build,
    }
}
