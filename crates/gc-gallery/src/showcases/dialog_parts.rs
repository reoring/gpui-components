//! A Kit `Dialog` composed from its parts: `DialogHeader` with `DialogTitle` and
//! `DialogDescription`, a body, and a `DialogFooter` whose `DialogClose` cancels and whose
//! `DialogAction` confirms (`on_ok`). It opens once the window has its `Root` (`window.defer`);
//! the page's Edit button is the same dialog in its declarative form, `Dialog::trigger`.
//!
//! The body's switches live in their own entity, made before the dialog opens, so they redraw
//! inside the dialog layer. Save copies them to the page; Cancel, Escape and the close button
//! leave the page as it was.

use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::dialog::{
    Dialog, DialogAction, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogTitle,
};
use gc_showcase::gpui_kit::component::switch::Switch;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, IconName, Sizable as _, WindowExt as _, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement as _,
    Render, Styled as _, WeakEntity, Window, div, px,
};
use gc_showcase::{Showcase, Subject, stage};

/// Notification preferences: the page keeps the saved copy, the dialog body edits a draft.
#[derive(Clone, Copy)]
struct Prefs {
    email: bool,
    push: bool,
}

impl Prefs {
    fn summary(self) -> String {
        let word = |on: bool| if on { "on" } else { "off" };
        format!("Email {}, push {}.", word(self.email), word(self.push))
    }
}

/// The dialog's body: the draft preferences and their switches.
struct Draft(Prefs);

impl Render for Draft {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .gap_3()
            .child(
                Switch::new("email")
                    .label("Email me about mentions")
                    .checked(self.0.email)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.0.email = *checked;
                        cx.notify();
                    })),
            )
            .child(
                Switch::new("push")
                    .label("Push notifications")
                    .checked(self.0.push)
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.0.push = *checked;
                        cx.notify();
                    })),
            )
    }
}

struct DialogParts {
    saved: Prefs,
    draft: Entity<Draft>,
}

/// The dialog, for both `window.open_dialog` and `Dialog::trigger`. Save copies the draft to the
/// page; every way of closing then resets the draft to what the page holds.
fn edit_dialog(dialog: Dialog, page: WeakEntity<DialogParts>, draft: Entity<Draft>) -> Dialog {
    let (body, saving, closing, page_on_close) =
        (draft.clone(), draft.clone(), draft, page.clone());
    dialog
        .w(px(400.))
        .content(move |content, _, _| {
            content
                .child(
                    DialogHeader::new()
                        .child(DialogTitle::new().child("Notifications"))
                        .child(
                            DialogDescription::new()
                                .child("Choose how we tell you about activity in your workspace."),
                        ),
                )
                .child(body.clone())
                .child(
                    DialogFooter::new()
                        .child(DialogClose::new().trigger(|button| button.label("Cancel")))
                        .child(
                            DialogAction::new().child(Button::new("save").primary().label("Save")),
                        ),
                )
        })
        .on_ok(move |_, _, cx| {
            let prefs = saving.read(cx).0;
            page.update(cx, |page, cx| {
                page.saved = prefs;
                cx.notify();
            })
            .ok();
            true
        })
        .on_close(move |_, _, cx| {
            if let Some(page) = page_on_close.upgrade() {
                let saved = page.read(cx).saved;
                closing.update(cx, |draft, cx| {
                    draft.0 = saved;
                    cx.notify();
                });
            }
        })
}

impl DialogParts {
    fn open(&self, window: &mut Window, cx: &mut Context<Self>) {
        let (page, draft) = (cx.entity().downgrade(), self.draft.clone());
        window.open_dialog(cx, move |dialog, _, _| {
            edit_dialog(dialog, page.clone(), draft.clone())
        });
    }
}

impl Render for DialogParts {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let saved = self.saved;
        let edit = edit_dialog(Dialog::new(cx), cx.entity().downgrade(), self.draft.clone())
            .trigger(
                Button::new("edit")
                    .outline()
                    .small()
                    .icon(IconName::Bell)
                    .label("Edit"),
            );
        stage(cx).child(
            v_flex()
                .gap_2()
                .items_start()
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Notification settings"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(saved.summary()),
                )
                .child(edit),
        )
    }
}

fn build(window: &mut Window, cx: &mut App) -> AnyView {
    let saved = Prefs {
        email: true,
        push: false,
    };
    let draft = cx.new(|_| Draft(saved));
    let view = cx.new(|_| DialogParts { saved, draft });
    // The Kit's Root wraps the view after `build`: open the dialog once it does.
    let page = view.downgrade();
    window.defer(cx, move |window, cx| {
        page.update(cx, |page, cx| page.open(window, cx)).ok();
    });
    view.into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "dialog-parts",
        title: "Dialog from its parts",
        subject: Subject::Component("Dialog"),
        size: (720, 420),
        source: include_str!("dialog_parts.rs"),
        build,
    }
}
