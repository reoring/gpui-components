//! Two Kit `Collapsible` sections whose open state lives in the view: a section's children always
//! show, its `content` only while open. The first starts open, the second closed; each header
//! button toggles its own section, which reveals with the Kit's motion (`motion_id`).

use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::collapsible::Collapsible;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, FontWeight, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

struct CollapsibleSections {
    /// Open state of each section, by index.
    open: [bool; 2],
}

impl CollapsibleSections {
    /// One bordered section: a header row with its toggle, then `lines` while open.
    fn section(
        &self,
        ix: usize,
        title: &'static str,
        summary: &'static str,
        lines: &[&'static str],
        cx: &mut Context<Self>,
    ) -> Collapsible {
        let open = self.open[ix];
        let muted = cx.theme().muted_foreground;
        Collapsible::new()
            .open(open)
            .motion_id(("section", ix))
            .gap_2()
            .p_3()
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius_lg)
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        v_flex()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                            .child(div().text_sm().text_color(muted).child(summary)),
                    )
                    .child(
                        Button::new(("toggle", ix))
                            .ghost()
                            .small()
                            .icon(if open {
                                IconName::ChevronUp
                            } else {
                                IconName::ChevronDown
                            })
                            .label(if open { "Hide" } else { "Show" })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.open[ix] = !this.open[ix];
                                cx.notify();
                            })),
                    ),
            )
            .content(
                v_flex()
                    .gap_1()
                    .text_sm()
                    .children(lines.iter().map(|line| div().child(*line))),
            )
    }
}

impl Render for CollapsibleSections {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let order = self.section(
            0,
            "Order #1042",
            "3 items, shipped",
            &["Keyboard ×1", "USB-C cable ×2", "Desk mat ×1"],
            cx,
        );
        let notes = self.section(
            1,
            "Release notes",
            "Version 2.4",
            &[
                "Faster start-up",
                "New dark theme",
                "Fixed printing on Linux",
            ],
            cx,
        );
        stage(cx).child(v_flex().gap_3().child(order).child(notes))
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| CollapsibleSections {
        open: [true, false],
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "collapsible-sections",
        title: "Collapsible sections",
        subject: Subject::Component("Collapsible"),
        size: (480, 384),
        source: include_str!("collapsible_sections.rs"),
        build,
    }
}
