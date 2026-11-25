//! A Kit `Rating` of stars: a five-star rating with its value beside it, the three sizes, a
//! ten-star scale, a rating in the theme's danger colour and a disabled one. The view holds
//! every value and `on_click` writes it back. Clicking an empty star fills up to it; clicking a
//! filled star empties it and the ones after it, so the rating drops to the star before (Kit
//! 0.8.0's rule: with three stars, clicking the first leaves none).

use gc_showcase::gpui_kit::component::rating::Rating;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Size, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

struct RatingValues {
    review: usize,
    sized: usize,
    scale: usize,
    loved: usize,
}

/// One labelled row: the label, the ratings, then what they hold.
fn row(label: &'static str, content: impl IntoElement, value: String, cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    h_flex()
        .gap_4()
        .child(
            div()
                .w_20()
                .flex_none()
                .text_sm()
                .text_color(muted)
                .child(label),
        )
        .child(content)
        .child(div().text_sm().text_color(muted).child(value))
}

impl Render for RatingValues {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sizes = [Size::Small, Size::Medium, Size::Large]
            .into_iter()
            .enumerate();
        let sizes: Vec<Rating> = sizes
            .map(|(ix, size)| {
                Rating::new(("sized", ix))
                    .with_size(size)
                    .value(self.sized)
                    .on_click(cx.listener(|this, value: &usize, _, cx| {
                        this.sized = *value;
                        cx.notify();
                    }))
            })
            .collect();

        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row(
                    "Five stars",
                    Rating::new("review")
                        .value(self.review)
                        .on_click(cx.listener(|this, value: &usize, _, cx| {
                            this.review = *value;
                            cx.notify();
                        })),
                    format!("{} of 5", self.review),
                    cx,
                ))
                .child(row(
                    "Sizes",
                    h_flex().items_center().gap_4().children(sizes),
                    format!("{} of 5", self.sized),
                    cx,
                ))
                .child(row(
                    "Ten stars",
                    Rating::new("scale")
                        .max(10)
                        .value(self.scale)
                        .on_click(cx.listener(|this, value: &usize, _, cx| {
                            this.scale = *value;
                            cx.notify();
                        })),
                    format!("{} of 10", self.scale),
                    cx,
                ))
                .child(row(
                    "Colour",
                    Rating::new("loved")
                        .color(cx.theme().danger)
                        .value(self.loved)
                        .on_click(cx.listener(|this, value: &usize, _, cx| {
                            this.loved = *value;
                            cx.notify();
                        })),
                    format!("{} of 5", self.loved),
                    cx,
                ))
                .child(row(
                    "Disabled",
                    Rating::new("disabled").value(4).disabled(true),
                    "4 of 5".to_owned(),
                    cx,
                )),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| RatingValues {
        review: 3,
        sized: 4,
        scale: 7,
        loved: 5,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "rating-values",
        title: "Rating",
        subject: Subject::Component("Rating"),
        size: (600, 248),
        source: include_str!("rating_values.rs"),
        build,
    }
}
