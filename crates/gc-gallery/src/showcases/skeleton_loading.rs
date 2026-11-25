//! Kit `Skeleton` placeholders shaped like the content they stand in for: a profile card while it
//! loads (turn the switch on to show the loaded card in its place), the `secondary` colour, and
//! bare shapes sized with ordinary styles.

use gc_showcase::gpui_kit::component::avatar::Avatar;
use gc_showcase::gpui_kit::component::skeleton::Skeleton;
use gc_showcase::gpui_kit::component::switch::Switch;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, Context, Div, FontWeight, IntoElement,
    ParentElement as _, Render, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

struct SkeletonLoading {
    loaded: bool,
}

/// A bordered card over a caption.
fn card(caption: &'static str, body: impl IntoElement, cx: &App) -> Div {
    v_flex()
        .gap_2()
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(caption),
        )
        .child(
            div()
                .w_64()
                .h_20()
                .p_4()
                .border_1()
                .border_color(cx.theme().border)
                .rounded(cx.theme().radius_lg)
                .child(body),
        )
}

/// The placeholder of a profile row: an avatar (round unless the theme is square) and two lines
/// of text.
fn profile_skeleton(secondary: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let shape = |skeleton: Skeleton| {
        if secondary {
            skeleton.secondary()
        } else {
            skeleton
        }
    };
    h_flex()
        .gap_3()
        .child(
            shape(Skeleton::new())
                .size_12()
                .rounded(theme.radius_full()),
        )
        .child(
            v_flex()
                .flex_1()
                .gap_2()
                .child(shape(Skeleton::new()).w_32().rounded(theme.radius))
                .child(shape(Skeleton::new()).w_24().h_3().rounded(theme.radius)),
        )
        .into_any_element()
}

fn profile(cx: &App) -> AnyElement {
    h_flex()
        .gap_3()
        // The Kit's medium avatar is 48 px, the size of the placeholder circle (`size_12`).
        .child(Avatar::new().name("Ada Lovelace"))
        .child(
            v_flex()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Ada Lovelace"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("Analyst, London"),
                ),
        )
        .into_any_element()
}

impl Render for SkeletonLoading {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let first = if self.loaded {
            profile(cx)
        } else {
            profile_skeleton(false, cx)
        };
        stage(cx).child(
            v_flex()
                .gap_5()
                .child(
                    Switch::new("loaded")
                        .label("Loaded")
                        .checked(self.loaded)
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            this.loaded = *checked;
                            cx.notify();
                        })),
                )
                .child(
                    h_flex()
                        .gap_6()
                        .child(card(
                            if self.loaded { "Loaded" } else { "Loading" },
                            first,
                            cx,
                        ))
                        .child(card("Secondary", profile_skeleton(true, cx), cx)),
                )
                .child(
                    v_flex()
                        .gap_2()
                        .child(
                            div()
                                .text_sm()
                                .text_color(cx.theme().muted_foreground)
                                .child("Shapes"),
                        )
                        .child(
                            h_flex()
                                .gap_3()
                                .child(Skeleton::new().w_40().h_24().rounded(cx.theme().radius_lg))
                                .child(
                                    v_flex()
                                        .gap_2()
                                        .child(Skeleton::new().w_72().rounded(cx.theme().radius))
                                        .child(Skeleton::new().w_64().rounded(cx.theme().radius))
                                        .child(Skeleton::new().w_56().rounded(cx.theme().radius))
                                        .child(
                                            Skeleton::new().w_20().h_8().rounded(cx.theme().radius),
                                        ),
                                ),
                        ),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| SkeletonLoading { loaded: false }).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "skeleton-loading",
        title: "Skeleton loading placeholders",
        subject: Subject::Component("Skeleton"),
        size: (620, 352),
        source: include_str!("skeleton_loading.rs"),
        build,
    }
}
