//! Usage example of the `review-dialog` template when a change cannot be confirmed: the lines
//! show what scaling would do, and the reason under them, in the danger tone, says why it is not
//! allowed; the confirming button is disabled and Enter does nothing. Escape, Cancel and the close
//! button still answer, returning the focus to what had it before.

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

struct ReviewBlockedDemo {
    focus: FocusHandle,
    answer: Option<ReviewChoice>,
}

impl ReviewBlockedDemo {
    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The button that asked keeps the focus; without a focus inside the page, the page takes
        // it, so the answer has somewhere to return it to.
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let review = Review {
            title: "Change Deployment web in shop".into(),
            action: "Scale".into(),
            inputs: vec![],
            change: Change::Lines(vec![Line {
                path: "spec.replicas".into(),
                before: Some("3".into()),
                after: Some("0".into()),
            }]),
            blocked: Some("Your account may read Deployments in shop but not change them.".into()),
            note: "".into(),
            confirm: "Scale".into(),
            destructive: false,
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

impl Render for ReviewBlockedDemo {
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
                        .label("Scale to zero")
                        .on_click(cx.listener(|this, _, window, cx| this.ask(window, cx))),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let view = cx.new(|cx| ReviewBlockedDemo {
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
        id: "review-dialog-blocked",
        title: "Review dialog, not allowed",
        subject: Subject::Template("review-dialog"),
        size: (900, 420),
        source: include_str!("review_dialog_blocked.rs"),
        build,
    }
}
