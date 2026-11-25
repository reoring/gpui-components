//! Kit `HoverCard`s on a document's reviewers: rest the pointer on a reviewer and, after the open
//! delay, a profile card appears; it stays while the pointer is over the trigger or the card. The
//! line above the reviewers follows `on_open_change` (above, because the card opens below its
//! trigger and would cover it). A hover card opens only on hover and has no open state to set, so
//! a still render shows the triggers and the hint, never a card.

use std::time::Duration;

use gc_showcase::gpui_kit::component::avatar::Avatar;
use gc_showcase::gpui_kit::component::hover_card::HoverCard;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, FontWeight, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

/// (name, role) of each reviewer.
const REVIEWERS: [(&str, &str); 2] = [
    (
        "Ada Lovelace",
        "Writes the first programs. Joined March 1843.",
    ),
    ("Grace Hopper", "Builds compilers. Reviewer since 1952."),
];

struct HoverCardProfile {
    /// The reviewer whose card is open.
    open: Option<usize>,
}

impl Render for HoverCardProfile {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let cards: Vec<_> = REVIEWERS
            .iter()
            .enumerate()
            .map(|(ix, &(name, role))| {
                HoverCard::new(("reviewer", ix))
                    .open_delay(Duration::from_millis(300))
                    .on_open_change(cx.listener(move |this, open: &bool, _, cx| {
                        if *open {
                            this.open = Some(ix);
                        } else if this.open == Some(ix) {
                            this.open = None;
                        }
                        cx.notify();
                    }))
                    .trigger(
                        h_flex()
                            .gap_2()
                            .child(Avatar::new().name(name).small())
                            .child(div().text_sm().font_weight(FontWeight::MEDIUM).child(name)),
                    )
                    .content(move |_, _, cx| {
                        h_flex()
                            .w_72()
                            .gap_3()
                            .items_start()
                            .child(Avatar::new().name(name).large())
                            .child(
                                // Takes the rest of the card's width, so the role wraps.
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_1()
                                    .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(role),
                                    ),
                            )
                    })
            })
            .collect();
        let status: SharedString = match self.open {
            Some(ix) => format!("{}'s card is open.", REVIEWERS[ix].0).into(),
            None => "Rest the pointer on a reviewer to open their card.".into(),
        };
        stage(cx).child(
            v_flex()
                .gap_3()
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Roadmap 2027"),
                )
                .child(div().text_sm().text_color(muted).child(status))
                .child(
                    h_flex()
                        .gap_5()
                        .child(div().text_sm().text_color(muted).child("Reviewers"))
                        .children(cards),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| HoverCardProfile { open: None }).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "hover-card-profile",
        title: "Hover card on a mention",
        subject: Subject::Component("HoverCard"),
        size: (520, 220),
        source: include_str!("hover_card_profile.rs"),
        build,
    }
}
