//! Usage example of the `review-dialog` template for a delete: a change with no lines to show, so
//! the dialog is as compact as a destructive confirmation, with a note saying the delete can still
//! be cancelled while it waits. The confirming button is destructive: Enter does not delete unless
//! that button has the focus. Every answer returns the focus to what had it before.

use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::review_dialog::{Change, Review, ReviewChoice, ReviewEvent, open_review_dialog};

struct ReviewDeleteDemo {
    focus: FocusHandle,
    answer: Option<ReviewChoice>,
}

impl ReviewDeleteDemo {
    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The button that asked keeps the focus; without a focus inside the page, the page takes
        // it, so the answer has somewhere to return it to.
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let review = Review {
            title: "Delete Pod web-7f9c4-x2kqp in shop".into(),
            // The title already says what was pressed.
            action: "".into(),
            inputs: vec![],
            change: Change::Lines(vec![]),
            blocked: None,
            note: "Waits 5 seconds and can be cancelled.".into(),
            confirm: "Delete".into(),
            destructive: true,
        };
        let view = cx.entity().downgrade();
        open_review_dialog(review, window, cx, move |event, _, cx| {
            let ReviewEvent::Answer(choice) = event else {
                return;
            };
            view.update(cx, |this, cx| {
                this.answer = Some(choice);
                cx.notify();
            })
            .ok();
        });
    }
}

impl Render for ReviewDeleteDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = match self.answer {
            None => SharedString::from("Pod in shop · Running on worker-2"),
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
                        .child("web-7f9c4-x2kqp"),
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
                    Button::new("delete-pod")
                        .small()
                        .danger()
                        .label("Delete pod")
                        .on_click(cx.listener(|this, _, window, cx| this.ask(window, cx))),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let view = cx.new(|cx| ReviewDeleteDemo {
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
        id: "review-dialog-delete",
        title: "Review dialog, a delete",
        subject: Subject::Template("review-dialog"),
        size: (800, 340),
        source: include_str!("review_dialog_delete.rs"),
        build,
    }
}
