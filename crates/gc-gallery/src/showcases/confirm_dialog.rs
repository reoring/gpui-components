//! Usage example of the `confirm-dialog` template: a document page asks Save / Don't Save / Cancel
//! before closing a document with unsaved changes. Don't Save stands apart on the leading edge;
//! Enter without a focused button saves. Every answer returns the focus to what had it: the Close
//! document button when the keyboard pressed it, otherwise the page, which takes the focus before
//! asking. The page notes the answer in a status line where a real application would save or
//! close.

use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::confirm_dialog::{Question, UnsavedChoice, ask_unsaved_changes};

struct ConfirmDialogDemo {
    focus: FocusHandle,
    answer: Option<UnsavedChoice>,
}

impl ConfirmDialogDemo {
    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The button that asked keeps the focus; without a focus inside the page, the page takes
        // it, so the answer has somewhere to return it to.
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let question = Question {
            title: "Save changes to “Roadmap.md”?".into(),
            detail: "Your changes will be lost if you don't save them.".into(),
        };
        let view = cx.entity().downgrade();
        ask_unsaved_changes(question, window, cx, move |choice, _, cx| {
            view.update(cx, |this, cx| {
                this.answer = Some(choice);
                cx.notify();
            })
            .ok();
        });
    }
}

impl Render for ConfirmDialogDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = match self.answer {
            None => SharedString::from("Edited 2 minutes ago, not saved."),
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
                        .id("answer")
                        .role(Role::Status)
                        .aria_label(status.clone())
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(status),
                )
                .child(
                    Button::new("close-document")
                        .small()
                        .label("Close document")
                        .on_click(cx.listener(|this, _, window, cx| this.ask(window, cx))),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let view = cx.new(|cx| ConfirmDialogDemo {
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
        id: "confirm-dialog",
        title: "Confirm dialog, unsaved changes",
        subject: Subject::Template("confirm-dialog"),
        size: (800, 340),
        source: include_str!("confirm_dialog.rs"),
        build,
    }
}
