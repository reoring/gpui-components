//! Usage example of the `review-dialog` template when what a change does cannot be read: the
//! cluster refused the dry run, so the dialog says why and shows what will be sent instead. The
//! change can still be confirmed; Enter applies. Every answer returns the focus to what had it
//! before.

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

struct ReviewUnavailableDemo {
    focus: FocusHandle,
    answer: Option<ReviewChoice>,
}

impl ReviewUnavailableDemo {
    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The button that asked keeps the focus; without a focus inside the page, the page takes
        // it, so the answer has somewhere to return it to.
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let review = Review {
            title: "Change Deployment web in shop".into(),
            action: "Pause rollout".into(),
            inputs: vec![],
            change: Change::Unavailable {
                reason: "The cluster does not offer a dry run of this change, so what it would \
                         do cannot be shown."
                    .into(),
                sent: vec![Line {
                    path: "spec.paused".into(),
                    before: None,
                    after: Some("true".into()),
                }],
            },
            blocked: None,
            note: "".into(),
            confirm: "Pause".into(),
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

impl Render for ReviewUnavailableDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = match self.answer {
            None => SharedString::from("Deployment in shop · rolling out"),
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
                    Button::new("pause-rollout")
                        .small()
                        .label("Pause rollout")
                        .on_click(cx.listener(|this, _, window, cx| this.ask(window, cx))),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let view = cx.new(|cx| ReviewUnavailableDemo {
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
        id: "review-dialog-unavailable",
        title: "Review dialog, change not readable",
        subject: Subject::Template("review-dialog"),
        size: (900, 480),
        source: include_str!("review_dialog_unavailable.rs"),
        build,
    }
}
