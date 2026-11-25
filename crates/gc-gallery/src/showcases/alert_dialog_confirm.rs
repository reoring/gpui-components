//! A Kit `AlertDialog` asking before something is destroyed: an icon, a title, a description, and
//! the default footer built from its button props (Cancel plus a danger Delete). It opens once
//! the window has its `Root` (`window.defer`). An alert dialog never closes from a click outside;
//! Delete, Cancel and Escape answer, and the page shows the answer. Restore undoes the deletion.

use gc_showcase::gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants as _};
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Sizable as _, WindowExt as _, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, FontWeight, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    Unanswered,
    Deleted,
    Kept,
    Restored,
}

struct AlertDialogConfirm {
    answer: Answer,
}

impl AlertDialogConfirm {
    fn ask(&self, window: &mut Window, cx: &mut Context<Self>) {
        let page = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, cx| {
            let (on_ok, on_cancel) = (page.clone(), page.clone());
            alert
                .icon(Icon::new(IconName::TriangleAlert).text_color(cx.theme().danger))
                .title("Delete “Website redesign”?")
                .description("The project and its 24 files are removed for everyone.")
                .confirm()
                .ok_text("Delete")
                .ok_variant(ButtonVariant::Danger)
                .on_ok(move |_, _, cx| {
                    on_ok
                        .update(cx, |page, cx| page.answer(Answer::Deleted, cx))
                        .ok();
                    true
                })
                .on_cancel(move |_, _, cx| {
                    on_cancel
                        .update(cx, |page, cx| page.answer(Answer::Kept, cx))
                        .ok();
                    true
                })
        });
    }

    fn answer(&mut self, answer: Answer, cx: &mut Context<Self>) {
        self.answer = answer;
        cx.notify();
    }
}

impl Render for AlertDialogConfirm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = match self.answer {
            Answer::Unanswered => "Waiting for an answer.",
            Answer::Deleted => "Deleted.",
            Answer::Kept => "Kept: the deletion was cancelled.",
            Answer::Restored => "Restored: the project is back.",
        };
        let deleted = self.answer == Answer::Deleted;
        stage(cx).child(
            v_flex()
                .gap_2()
                .items_start()
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Website redesign"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(status),
                )
                .child(if deleted {
                    Button::new("restore")
                        .small()
                        .outline()
                        .label("Restore")
                        .on_click(cx.listener(|this, _, _, cx| this.answer(Answer::Restored, cx)))
                } else {
                    Button::new("delete")
                        .small()
                        .danger()
                        .icon(IconName::Delete)
                        .label("Delete project")
                        .on_click(cx.listener(|this, _, window, cx| this.ask(window, cx)))
                }),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let view = cx.new(|_| AlertDialogConfirm {
        answer: Answer::Unanswered,
    });
    // The Kit's Root wraps the view after `build`: open the dialog once it does.
    let page = view.downgrade();
    window.defer(cx, move |window, cx| {
        page.update(cx, |page, cx| page.ask(window, cx)).ok();
    });
    view.into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "alert-dialog-confirm",
        title: "Alert dialog, destructive confirmation",
        subject: Subject::Component("AlertDialog"),
        size: (720, 360),
        source: include_str!("alert_dialog_confirm.rs"),
        build,
    }
}
