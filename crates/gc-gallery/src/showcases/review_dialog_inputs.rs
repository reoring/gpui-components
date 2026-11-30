//! Usage example of the `review-dialog` template with a choice and a text: Set image asks which
//! container (five, so a select), the image (a text field, which has the focus as the dialog
//! opens) and the pull policy (three, so a segmented control). Every edit is reported to the page,
//! which answers at once with a new review: a line for the image when it differs from the
//! container's, a line for the pull policy when it differs from `IfNotPresent`. An empty image is
//! a problem under the field and disables Set image. Enter in the field sets it when it can.

use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::review_dialog::{
    Change, InputKind, Line, OpenReview, Review, ReviewChoice, ReviewEvent, ReviewInput,
    open_review_dialog,
};

/// The deployment's containers and the image each runs now.
const CONTAINERS: [(&str, &str); 5] = [
    ("web", "registry.example.com/shop/web:1.5.0"),
    ("sidecar", "registry.example.com/mesh/proxy:2.3.1"),
    ("metrics", "registry.example.com/tools/exporter:0.9.4"),
    ("migrate", "registry.example.com/shop/migrate:1.5.0"),
    ("cache", "redis:7.4"),
];
const POLICIES: [&str; 3] = ["Always", "IfNotPresent", "Never"];
/// The pull policy every container has now.
const POLICY: &str = "IfNotPresent";

/// What the person has given so far.
#[derive(Clone)]
struct Given {
    container: SharedString,
    image: SharedString,
    policy: SharedString,
}

impl Given {
    fn start() -> Self {
        Self {
            container: CONTAINERS[0].0.into(),
            image: CONTAINERS[0].1.into(),
            policy: POLICY.into(),
        }
    }

    fn set(&mut self, input: &str, text: SharedString) {
        match input {
            "container" => self.container = text,
            "image" => self.image = text,
            _ => self.policy = text,
        }
    }

    /// The review the page shows for what is given.
    fn review(&self) -> Review {
        let path =
            |member: &str| format!("spec.template.spec.containers[{}].{member}", self.container);
        let line = |member, before: &str, after: &SharedString| {
            (before != after.as_ref()).then(|| Line {
                path: path(member).into(),
                before: Some(before.to_owned().into()),
                after: Some(after.clone()),
            })
        };
        let image = self.image.trim();
        let current = (CONTAINERS.iter())
            .find(|(name, _)| *name == self.container.as_ref())
            .map_or("", |(_, image)| image);
        let lines = [
            (!image.is_empty())
                .then(|| line("image", current, &image.to_owned().into()))
                .flatten(),
            line("imagePullPolicy", POLICY, &self.policy),
        ];
        let choice = |options: &[&str]| InputKind::Choice {
            options: options.iter().map(|&option| option.into()).collect(),
        };
        let input = |id: &str, title: &str, kind, text: &SharedString| ReviewInput {
            id: id.to_owned().into(),
            title: title.to_owned().into(),
            kind,
            text: text.clone(),
            problem: None,
        };
        let names: Vec<&str> = CONTAINERS.iter().map(|(name, _)| *name).collect();
        Review {
            title: "Change Deployment web in shop".into(),
            action: "Set image".into(),
            inputs: vec![
                input("container", "Container", choice(&names), &self.container),
                ReviewInput {
                    problem: image.is_empty().then(|| "An image is required.".into()),
                    ..input("image", "Image", InputKind::Text, &self.image)
                },
                input("policy", "Pull policy", choice(&POLICIES), &self.policy),
            ],
            change: Change::Lines(lines.into_iter().flatten().collect()),
            blocked: None,
            note: "".into(),
            confirm: "Set image".into(),
            destructive: false,
        }
    }
}

struct ReviewInputsDemo {
    focus: FocusHandle,
    given: Given,
    open: Option<OpenReview>,
    answer: Option<ReviewChoice>,
}

impl ReviewInputsDemo {
    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The button that asked keeps the focus; without a focus inside the page, the page takes
        // it, so the answer has somewhere to return it to.
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        self.given = Given::start();
        let view = cx.entity().downgrade();
        let review = self.given.review();
        self.open = open_review_dialog(review, window, cx, move |event, _, cx| {
            view.update(cx, |this, cx| this.on_event(event, cx)).ok();
        });
    }

    fn on_event(&mut self, event: ReviewEvent, cx: &mut Context<Self>) {
        match event {
            ReviewEvent::Edit { input, text } => {
                self.given.set(&input, text);
                if let Some(open) = &self.open {
                    open.show(self.given.review(), cx);
                }
            }
            ReviewEvent::Answer(choice) => {
                self.open = None;
                self.answer = Some(choice);
                cx.notify();
            }
        }
    }
}

impl Render for ReviewInputsDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = match self.answer {
            None => SharedString::from("Deployment in shop · 5 containers"),
            Some(choice) => SharedString::from(format!("Answered {choice:?}.")),
        };
        stage(cx).track_focus(&self.focus).child(
            v_flex()
                .gap_2()
                .items_start()
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("web"),
                )
                .child(
                    div()
                        .id("answer")
                        .role(Role::Status)
                        .aria_label(status.clone())
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(status),
                )
                .child(
                    Button::new("set-image")
                        .small()
                        .label("Set image…")
                        .on_click(cx.listener(|this, _, window, cx| this.ask(window, cx))),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let view = cx.new(|cx| ReviewInputsDemo {
        focus: cx.focus_handle(),
        given: Given::start(),
        open: None,
        answer: None,
    });
    // The Kit's Root wraps the view after `build`: open the dialog once it does.
    let demo = view.downgrade();
    window.defer(cx, move |window, cx| {
        demo.update(cx, |demo, cx| demo.ask(window, cx)).ok();
    });
    view.into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "review-dialog-inputs",
        title: "Review dialog, a choice and a text",
        subject: Subject::Template("review-dialog"),
        size: (900, 600),
        source: include_str!("review_dialog_inputs.rs"),
        build,
    }
}
