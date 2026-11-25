//! A Kit `Carousel` composed from its parts around one `CarouselState`: `CarouselContent` with
//! four `CarouselItem` slides, `CarouselPrevious` and `CarouselNext` beside the frame, and a
//! `CarouselPagination` row. The arrows, the numbered pages and the arrow keys (once the carousel
//! has focus) move the selection; the line below follows it. It starts on the second slide, so
//! both arrows are enabled.

use gc_showcase::gpui_kit::component::carousel::{
    Carousel, CarouselContent, CarouselItem, CarouselNext, CarouselPagination,
    CarouselPaginationItem, CarouselPrevious, CarouselState,
};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement as _,
    Render, Styled as _, Window, div, px,
};
use gc_showcase::{Showcase, Subject, stage};

/// (icon, title, line) of each slide.
const SLIDES: [(IconName, &str, &str); 4] = [
    (
        IconName::Inbox,
        "Inbox zero",
        "Everything filed, nothing waiting.",
    ),
    (
        IconName::Calendar,
        "Plan the week",
        "Drag tasks onto the days they belong to.",
    ),
    (
        IconName::Bell,
        "Stay in the loop",
        "Mentions and replies, nothing else.",
    ),
    (
        IconName::Star,
        "Keep favourites",
        "Star what you open every day.",
    ),
];

struct CarouselSlides {
    state: Entity<CarouselState>,
}

impl Render for CarouselSlides {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = &self.state;
        let selected = state.read(cx).selected_index().unwrap_or(0);
        let theme = cx.theme();
        let slides = SLIDES.iter().enumerate().map(|(ix, (icon, title, line))| {
            CarouselItem::new(("slide", ix), ix, state).child(
                v_flex()
                    .h_full()
                    .gap_2()
                    .items_center()
                    .justify_center()
                    .bg(theme.muted)
                    .rounded(theme.radius_lg)
                    .child(Icon::new(icon.clone()).large())
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(*title))
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(*line),
                    ),
            )
        });
        let pages = (0..SLIDES.len()).map(|ix| {
            CarouselPaginationItem::new(("page", ix), ix, state)
                .small()
                .child((ix + 1).to_string())
        });
        stage(cx).child(
            v_flex()
                .gap_3()
                .items_center()
                .child(
                    Carousel::new("tour", state)
                        .w(px(360.))
                        .accessibility_label("Product tour")
                        .child(CarouselContent::new(state).h(px(150.)).children(slides))
                        .child(CarouselPrevious::new(state))
                        .child(CarouselNext::new(state))
                        .child(CarouselPagination::new().children(pages)),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(format!("Slide {} of {}", selected + 1, SLIDES.len())),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    let state = cx.new(|_| CarouselState::new(SLIDES.len()).with_selected_index(1));
    cx.new(|cx| {
        cx.observe(&state, |_, _, cx| cx.notify()).detach();
        CarouselSlides { state }
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "carousel-slides",
        title: "Carousel slides",
        subject: Subject::Component("Carousel"),
        size: (560, 272),
        source: include_str!("carousel_slides.rs"),
        build,
    }
}
