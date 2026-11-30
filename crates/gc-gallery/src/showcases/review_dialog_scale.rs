//! Usage example of the `review-dialog` template with an input: Scale asks for the number of
//! replicas in a number field, which has the focus as the dialog opens. Every edit is reported to
//! the page, which answers at once with a new review, as an application answers a dry run: the
//! line `spec.replicas 3 → n` follows what is typed, a number outside 0 to 10000 (or not a whole
//! number) is a problem under the field and disables Scale, and 3 changes nothing. The field keeps
//! the focus, the caret and what was typed across each new review. Enter scales when it can.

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

/// The deployment's replicas now.
const CURRENT: i64 = 3;
const MIN: i64 = 0;
const MAX: i64 = 10_000;

/// The review the page shows while the field reads `text`.
fn review(text: &str) -> Review {
    let replicas = (text.trim().parse::<i64>().ok()).filter(|n| (MIN..=MAX).contains(n));
    let (lines, problem, blocked) = match replicas {
        None => (
            vec![],
            Some(format!("A whole number from {MIN} to {MAX}.")),
            None,
        ),
        Some(CURRENT) => (vec![], None, Some("Nothing would change.")),
        Some(n) => {
            let line = Line {
                path: "spec.replicas".into(),
                before: Some(CURRENT.to_string().into()),
                after: Some(n.to_string().into()),
            };
            (vec![line], None, None)
        }
    };
    Review {
        title: "Change Deployment web in shop".into(),
        action: "Scale".into(),
        inputs: vec![ReviewInput {
            id: "replicas".into(),
            title: "Replicas".into(),
            kind: InputKind::Number { min: MIN, max: MAX },
            text: text.to_owned().into(),
            problem: problem.map(SharedString::from),
        }],
        change: Change::Lines(lines),
        blocked: blocked.map(SharedString::from),
        note: "".into(),
        confirm: "Scale".into(),
        destructive: false,
    }
}

/// The page: a deployment, a button that asks, and what was answered.
pub(super) struct ReviewScaleDemo {
    focus: FocusHandle,
    /// What the field reads as the dialog opens.
    start: &'static str,
    open: Option<OpenReview>,
    answer: Option<ReviewChoice>,
}

impl ReviewScaleDemo {
    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The button that asked keeps the focus; without a focus inside the page, the page takes
        // it, so the answer has somewhere to return it to.
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let view = cx.entity().downgrade();
        self.open = open_review_dialog(review(self.start), window, cx, move |event, _, cx| {
            view.update(cx, |this, cx| this.on_event(event, cx)).ok();
        });
    }

    fn on_event(&mut self, event: ReviewEvent, cx: &mut Context<Self>) {
        match event {
            // Validate, and show what the change would now do; the dialog keeps the field.
            ReviewEvent::Edit { text, .. } => {
                if let Some(open) = &self.open {
                    open.show(review(&text), cx);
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

impl Render for ReviewScaleDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = match self.answer {
            None => SharedString::from("Deployment in shop · 3 replicas"),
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
                    Button::new("scale")
                        .small()
                        .label("Scale…")
                        .on_click(cx.listener(|this, _, window, cx| this.ask(window, cx))),
                ),
        )
    }
}

/// The page, asking at once with the field reading `start`.
pub(super) fn build_from(start: &'static str, window: &mut Window, cx: &mut App) -> AnyView {
    let view = cx.new(|cx| ReviewScaleDemo {
        focus: cx.focus_handle(),
        start,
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

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    build_from("5", window, cx)
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "review-dialog-scale",
        title: "Review dialog, a number to give",
        subject: Subject::Template("review-dialog"),
        size: (900, 480),
        source: include_str!("review_dialog_scale.rs"),
        build,
    }
}
