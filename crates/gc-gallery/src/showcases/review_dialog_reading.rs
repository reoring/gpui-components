//! Usage example of the `review-dialog` template while the change is being read: Restart rollout
//! opens the dialog at once with `Change::Reading`, so the confirming button waits; the page plays
//! the cluster's dry run, which answers after 1.5 seconds (simulated time off screen), and hands the
//! open dialog the lines with `OpenReview::show`. The dialog is not reopened: what has the focus
//! inside it keeps it. Every answer returns the focus to what had it before.

use std::time::Duration;

use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::review_dialog::{
    Change, Line, Review, ReviewChoice, ReviewEvent, open_review_dialog,
};

/// How long the simulated dry run takes.
const READ_FOR: Duration = Duration::from_millis(1500);

struct ReviewReadingDemo {
    focus: FocusHandle,
    answer: Option<ReviewChoice>,
}

impl ReviewReadingDemo {
    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The button that asked keeps the focus; without a focus inside the page, the page takes
        // it, so the answer has somewhere to return it to.
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let reading = Review {
            title: "Change Deployment web in shop".into(),
            action: "Restart rollout".into(),
            inputs: vec![],
            change: Change::Reading,
            blocked: None,
            note: "".into(),
            confirm: "Restart".into(),
            destructive: false,
        };
        let ready = Review {
            change: Change::Lines(vec![Line {
                path: "spec.template.metadata.annotations.kubectl.kubernetes.io/restartedAt".into(),
                before: None,
                after: Some("2026-11-30T09:41:00Z".into()),
            }]),
            ..reading.clone()
        };
        let view = cx.entity().downgrade();
        let open = open_review_dialog(reading, window, cx, move |event, _, cx| {
            let ReviewEvent::Answer(choice) = event else {
                return;
            };
            view.update(cx, |this, cx| {
                this.answer = Some(choice);
                cx.notify();
            })
            .ok();
        });
        if let Some(open) = open {
            cx.spawn(async move |_, cx| {
                cx.background_executor().timer(READ_FOR).await;
                cx.update(|cx| open.show(ready, cx));
            })
            .detach();
        }
    }
}

impl Render for ReviewReadingDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = match self.answer {
            None => SharedString::from("Deployment in shop · restarted 3 days ago"),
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
                    Button::new("restart")
                        .small()
                        .label("Restart rollout")
                        .on_click(cx.listener(|this, _, window, cx| this.ask(window, cx))),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let view = cx.new(|cx| ReviewReadingDemo {
        focus: cx.focus_handle(),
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
        id: "review-dialog-reading",
        title: "Review dialog, reading the change",
        subject: Subject::Template("review-dialog"),
        size: (900, 440),
        source: include_str!("review_dialog_reading.rs"),
        build,
    }
}
