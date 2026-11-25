//! Usage example of the `form-dialog` template: a workspace page opens the invite dialog with the
//! address and the role already filled in, so the form is valid and Send invite is enabled. The
//! page accepts what the dialog sends and notes it where a real application would send the
//! invitation (or return `Err` with a message to keep the dialog open). Every way out returns the
//! focus to what had it: the Invite people button after a keyboard press, otherwise the page.

use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};
use gc_templates::form_dialog::{Invitation, open_invite_dialog};

struct FormDialogDemo {
    focus: FocusHandle,
    /// The last invitation sent; a real application sends it.
    sent: Option<Invitation>,
}

impl FormDialogDemo {
    fn invite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The button that asked keeps the focus; without a focus inside the page, the page takes
        // it, so the dialog has somewhere to return it to.
        if !self.focus.contains_focused(window, cx) {
            window.focus(&self.focus, cx);
        }
        let initial = Invitation {
            email: "grace@example.com".into(),
            role: "editor".into(),
            message: "".into(),
        };
        let view = cx.entity().downgrade();
        open_invite_dialog(initial, window, cx, move |invitation, _, cx| {
            view.update(cx, |this, cx| {
                this.sent = Some(invitation);
                cx.notify();
            })
            .map_err(|_| SharedString::from("The workspace page is gone."))
        });
    }
}

impl Render for FormDialogDemo {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = match &self.sent {
            None => SharedString::from("3 members · 1 pending invitation"),
            Some(sent) => SharedString::from(format!("Invited {} as {}.", sent.email, sent.role)),
        };
        stage(cx).track_focus(&self.focus).child(
            v_flex()
                .gap_2()
                .items_start()
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Acme workspace"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(status),
                )
                .child(
                    Button::new("invite")
                        .small()
                        .primary()
                        .label("Invite people")
                        .on_click(cx.listener(|this, _, window, cx| this.invite(window, cx))),
                ),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let view = cx.new(|cx| FormDialogDemo {
        focus: cx.focus_handle(),
        sent: None,
    });
    // The Kit's Root wraps the view after `build`: open the dialog once it does.
    let demo = view.downgrade();
    window.defer(cx, move |window, cx| {
        demo.update(cx, |demo, cx| demo.invite(window, cx)).ok();
    });
    view.into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "form-dialog",
        title: "Form dialog",
        subject: Subject::Template("form-dialog"),
        size: (900, 440),
        source: include_str!("form_dialog.rs"),
        build,
    }
}
