//! Usage example of the `review-dialog` template: a deployment's page asks before it applies a
//! patch, showing what the patch does as lines — a value changed, a label added, an annotation
//! removed, an image whose values stack because they do not fit beside the path. Enter applies
//! (the button is primary). Every answer returns the focus to what had it: the Edit button after
//! a keyboard press, otherwise the page. The page notes the answer where a real application would
//! send the patch.

use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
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

struct ReviewDialogDemo {
    focus: FocusHandle,
    answer: Option<ReviewChoice>,
}

fn line(path: &str, before: Option<&str>, after: Option<&str>) -> Line {
    Line {
        path: path.to_owned().into(),
        before: before.map(|text| text.to_owned().into()),
        after: after.map(|text| text.to_owned().into()),
    }
}

impl ReviewDialogDemo {
    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The button that asked keeps the focus; without a focus inside the page, the page takes
        // it, so the answer has somewhere to return it to.
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let review = Review {
            title: "Change Deployment web in shop".into(),
            action: "Edit".into(),
            inputs: vec![],
            change: Change::Lines(vec![
                line("spec.replicas", Some("3"), Some("5")),
                line("metadata.labels.tier", None, Some("web")),
                line("metadata.annotations.paused-by", Some("ops"), None),
                line(
                    "spec.template.spec.containers[0].image",
                    Some("registry.example.com/shop/web:1.4.2"),
                    Some("registry.example.com/shop/web:1.5.0"),
                ),
            ]),
            blocked: None,
            note: "".into(),
            confirm: "Apply".into(),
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

impl Render for ReviewDialogDemo {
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
                    Button::new("edit")
                        .small()
                        .primary()
                        .label("Edit")
                        .on_click(cx.listener(|this, _, window, cx| this.ask(window, cx))),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let view = cx.new(|cx| ReviewDialogDemo {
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
        id: "review-dialog",
        title: "Review dialog, a patch",
        subject: Subject::Template("review-dialog"),
        size: (900, 520),
        source: include_str!("review_dialog.rs"),
        build,
    }
}
