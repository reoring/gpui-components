//! The Kit's `GroupBox` in its three variants: `normal` (title and content, no surface), `fill`
//! (a tinted surface) and `outline` (a bordered surface), each with a title, a few settings and
//! a footer. The switches inside keep their state in the showcase and the footer counts what is
//! on, so each box responds when clicked.

use gc_showcase::gpui_kit::component::group_box::{
    GroupBox, GroupBoxVariant, GroupBoxVariants as _,
};
use gc_showcase::gpui_kit::component::h_flex;
use gc_showcase::gpui_kit::component::switch::Switch;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Render, Styled as _,
    Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const BOXES: [(&str, GroupBoxVariant); 3] = [
    ("Normal", GroupBoxVariant::Normal),
    ("Fill", GroupBoxVariant::Fill),
    ("Outline", GroupBoxVariant::Outline),
];

const SETTINGS: [&str; 3] = ["Notifications", "Auto-save", "Telemetry"];

struct GroupBoxVariants {
    on: [[bool; SETTINGS.len()]; BOXES.len()],
}

impl Render for GroupBoxVariants {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let boxes = BOXES.iter().enumerate().map(|(bx, &(title, variant))| {
            let on = self.on[bx];
            let count = on.iter().filter(|on| **on).count();
            GroupBox::new()
                .id(("box", bx))
                .with_variant(variant)
                .title(title)
                .footer(format!("{count} of {} on", SETTINGS.len()))
                .children(SETTINGS.iter().enumerate().map(|(ix, setting)| {
                    Switch::new(("switch", bx * SETTINGS.len() + ix))
                        .label(*setting)
                        .checked(on[ix])
                        .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                            this.on[bx][ix] = *checked;
                            cx.notify();
                        }))
                }))
        });

        stage(cx).child(
            h_flex()
                .items_start()
                .gap_6()
                .children(boxes.map(|group| div().flex_1().child(group))),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| GroupBoxVariants {
        on: [
            [true, false, false],
            [true, true, false],
            [false, true, true],
        ],
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "group-box-variants",
        title: "Group box variants",
        subject: Subject::Component("GroupBox"),
        size: (720, 240),
        source: include_str!("group_box_variants.rs"),
        build,
    }
}
