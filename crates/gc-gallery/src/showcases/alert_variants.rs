//! Every Kit `Alert` variant with its icon, title and description, the full-width banner style,
//! and a closable alert: its close button hides it, and a button brings it back.

use gc_showcase::gpui_kit::component::alert::Alert;
use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::{IconName, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _,
    Window,
};
use gc_showcase::{Showcase, Subject, stage};

struct AlertVariants {
    /// Whether the closable alert is showing; its close button clears this.
    closable_visible: bool,
}

impl Render for AlertVariants {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        stage(cx).child(
            v_flex()
                .gap_3()
                .child(
                    Alert::new("default", "Alerts sit inside the content they are about.")
                        .icon(IconName::Bell)
                        .title("Default"),
                )
                .child(
                    Alert::info("info", "A new version is available. Restart to update.")
                        .title("Info"),
                )
                .child(Alert::success("success", "All 128 files were synced.").title("Success"))
                .child(
                    Alert::warning("warning", "The disk is almost full: 2 GB left.")
                        .title("Warning"),
                )
                .child(
                    Alert::error("error", "The server did not answer. Try again later.")
                        .title("Error"),
                )
                .child(Alert::info("banner", "Banner: a one-line message across a page.").banner())
                .child(
                    Alert::warning("closable", "Click the close button to dismiss this alert.")
                        .title("Closable")
                        .visible(self.closable_visible)
                        .on_close(cx.listener(|this, _, _, cx| {
                            this.closable_visible = false;
                            cx.notify();
                        })),
                )
                // In a row, so the button keeps its own width instead of the column's.
                .children((!self.closable_visible).then(|| {
                    h_flex().child(
                        Button::new("show-again")
                            .small()
                            .label("Show the closable alert again")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.closable_visible = true;
                                cx.notify();
                            })),
                    )
                })),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| AlertVariants {
        closable_visible: true,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "alert-variants",
        title: "Alert variants",
        subject: Subject::Component("Alert"),
        size: (640, 568),
        source: include_str!("alert_variants.rs"),
        build,
    }
}
