//! Usage example of the `review-dialog` template with a long change: applying a ConfigMap's YAML
//! changes 200 keys. A caption over the lines counts them by what they do (160 changed, 20 added,
//! 20 removed). Short values sit beside their path; long ones stack under it, and the longest are
//! cut to three lines with the whole value in a tooltip. The lines scroll inside the dialog,
//! which stays within the window with its title and buttons in view; in a narrower window fewer
//! values fit beside their path and more lines stack. Every answer returns the focus to what had
//! it before.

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

struct ReviewLongDemo {
    focus: FocusHandle,
    answer: Option<ReviewChoice>,
}

/// The 200 lines: every tenth a long address changed, every tenth from the third a rule list
/// added, every tenth from the sixth a key removed, the rest a flag switched.
fn lines() -> Vec<Line> {
    (0..200)
        .map(|ix| {
            let address = |version: &str| {
                format!(
                    "https://config.example.com/shop/features/{ix:03}/rollout?region=eu-west-1\
                     &percent=25&cohort=beta&version={version}"
                )
            };
            let (before, after) = match ix % 10 {
                0 => (Some(address("v1")), Some(address("v2"))),
                3 => (
                    None,
                    Some("allow:orders.read,orders.write,payments.read;".repeat(6)),
                ),
                6 => (Some("enabled".to_owned()), None),
                _ => (Some("off".to_owned()), Some("on".to_owned())),
            };
            Line {
                path: format!("data.feature-{ix:03}").into(),
                before: before.map(Into::into),
                after: after.map(Into::into),
            }
        })
        .collect()
}

impl ReviewLongDemo {
    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The button that asked keeps the focus; without a focus inside the page, the page takes
        // it, so the answer has somewhere to return it to.
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let review = Review {
            title: "Change ConfigMap features in shop".into(),
            action: "Apply YAML".into(),
            inputs: vec![],
            change: Change::Lines(lines()),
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

impl Render for ReviewLongDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = match self.answer {
            None => SharedString::from("ConfigMap in shop · 200 keys"),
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
                        .child("features"),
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
                    Button::new("apply-yaml")
                        .small()
                        .label("Apply YAML")
                        .on_click(cx.listener(|this, _, window, cx| this.ask(window, cx))),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let view = cx.new(|cx| ReviewLongDemo {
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
        id: "review-dialog-long",
        title: "Review dialog, 200 lines",
        subject: Subject::Template("review-dialog"),
        size: (900, 640),
        source: include_str!("review_dialog_long.rs"),
        build,
    }
}
