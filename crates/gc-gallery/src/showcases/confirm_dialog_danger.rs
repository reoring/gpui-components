//! Usage example of the `confirm-dialog` template's destructive confirmation: a document page asks
//! before deleting the document, with the danger button named for the action. Enter does not
//! delete unless that button has the focus. Every answer returns the focus to what had it (the
//! Delete document button after a keyboard press, otherwise the page); the page notes the answer
//! where a real application would delete.

use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::confirm_dialog::{ConfirmChoice, Question, confirm_destructive};

struct ConfirmDangerDemo {
    focus: FocusHandle,
    answer: Option<ConfirmChoice>,
}

impl ConfirmDangerDemo {
    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The button that asked keeps the focus; without a focus inside the page, the page takes
        // it, so the answer has somewhere to return it to.
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let question = Question {
            title: "Delete “Roadmap.md”?".into(),
            detail: "The document and its version history are deleted for everyone in the \
                     workspace. This cannot be undone."
                .into(),
        };
        let view = cx.entity().downgrade();
        confirm_destructive(
            question,
            "Delete".into(),
            window,
            cx,
            move |choice, _, cx| {
                view.update(cx, |this, cx| {
                    this.answer = Some(choice);
                    cx.notify();
                })
                .ok();
            },
        );
    }
}

impl Render for ConfirmDangerDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = match self.answer {
            None => SharedString::from("Shared with 4 people."),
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
                        .child("Roadmap.md"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(status),
                )
                .child(
                    Button::new("delete-document")
                        .small()
                        .danger()
                        .label("Delete document")
                        .on_click(cx.listener(|this, _, window, cx| this.ask(window, cx))),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let view = cx.new(|cx| ConfirmDangerDemo {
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
        id: "confirm-dialog-danger",
        title: "Confirm dialog, destructive",
        subject: Subject::Template("confirm-dialog"),
        size: (800, 340),
        source: include_str!("confirm_dialog_danger.rs"),
        build,
    }
}
