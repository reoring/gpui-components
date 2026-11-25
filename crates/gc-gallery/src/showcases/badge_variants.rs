//! The Kit `Badge` on the element it decorates: a count (click the bell to add one, Clear to
//! empty it, which hides the badge), a count over its `max` (click the inbox to add one: it stays
//! `99+`), a dot, an icon, and theme colours.

use gc_showcase::gpui_kit::component::avatar::Avatar;
use gc_showcase::gpui_kit::component::badge::Badge;
use gc_showcase::gpui_kit::component::button::Button;
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

struct BadgeVariants {
    unread: usize,
    /// Messages in the inbox, always over the badge's `max`.
    inbox: usize,
}

/// A badged element centred in a fixed box over a short caption, so captions line up.
fn cell(badge: Badge, caption: &'static str, cx: &App) -> Div {
    v_flex()
        .w_24()
        .gap_2()
        .items_center()
        .child(div().h_20().flex().items_center().child(badge))
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(caption),
        )
}

impl Render for BadgeVariants {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (success, info) = (theme.success, theme.info);
        stage(cx).child(
            v_flex()
                .gap_5()
                .child(
                    h_flex()
                        .gap_4()
                        .items_start()
                        .child(cell(
                            Badge::new().count(self.unread).child(
                                Button::new("bell").outline().icon(IconName::Bell).on_click(
                                    cx.listener(|this, _, _, cx| {
                                        this.unread += 1;
                                        cx.notify();
                                    }),
                                ),
                            ),
                            "Count",
                            cx,
                        ))
                        .child(cell(
                            Badge::new().count(self.inbox).max(99).child(
                                Button::new("inbox")
                                    .outline()
                                    .icon(IconName::Inbox)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.inbox += 1;
                                        cx.notify();
                                    })),
                            ),
                            "Over max",
                            cx,
                        ))
                        .child(cell(
                            Badge::new().dot().child(Avatar::new().name("Ada Lovelace")),
                            "Dot",
                            cx,
                        ))
                        .child(cell(
                            Badge::new()
                                .icon(IconName::Check)
                                .color(success)
                                .child(Avatar::new().name("Grace Hopper")),
                            "Icon",
                            cx,
                        ))
                        .child(cell(
                            Badge::new()
                                .count(3)
                                .color(info)
                                .large()
                                .child(Avatar::new().name("Alan Turing").large()),
                            "Colour, large",
                            cx,
                        )),
                )
                .child(
                    h_flex()
                        .gap_3()
                        .child(
                            Button::new("clear")
                                .small()
                                .label("Clear")
                                .disabled(self.unread == 0)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.unread = 0;
                                    cx.notify();
                                })),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!(
                                    "{} unread, {} in the inbox. Click either to add one.",
                                    self.unread, self.inbox
                                )),
                        ),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| BadgeVariants {
        unread: 4,
        inbox: 1250,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "badge-variants",
        title: "Badge variants",
        subject: Subject::Component("Badge"),
        size: (620, 220),
        source: include_str!("badge_variants.rs"),
        build,
    }
}
