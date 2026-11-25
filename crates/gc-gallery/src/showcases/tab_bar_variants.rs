//! The Kit's `TabBar` of `Tab`s in every `TabVariant`, tabs with a prefix icon and a disabled
//! tab, and the four sizes. A `TabBar` only draws `selected_index`: each bar here keeps its own
//! selection in the showcase and answers `on_click`, so every bar switches when clicked.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::tab::{Tab, TabBar, TabVariant};
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Icon, Sizable as _, Size, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const TABS: [&str; 3] = ["Overview", "Activity", "Settings"];

const VARIANTS: [(&str, TabVariant); 6] = [
    ("Tab", TabVariant::Tab),
    ("Outline", TabVariant::Outline),
    ("Pill", TabVariant::Pill),
    ("Segmented", TabVariant::Segmented),
    ("Underline", TabVariant::Underline),
    ("Folder", TabVariant::Folder),
];

const SIZES: [(&str, Size); 4] = [
    ("XS", Size::XSmall),
    ("S", Size::Small),
    ("M", Size::Medium),
    ("L", Size::Large),
];

/// Bars in display order: the variants, the icon row, then the sizes.
const ICON_BAR: usize = VARIANTS.len();
const SIZE_BARS: usize = ICON_BAR + 1;

struct TabBarVariants {
    selected: [usize; SIZE_BARS + SIZES.len()],
}

/// One labelled row: the label in a fixed column, the content after it.
fn row(label: &'static str, content: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .gap_4()
        .child(
            div()
                .w_24()
                .flex_none()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .child(div().flex_1().child(content))
}

impl TabBarVariants {
    /// A bar whose selection lives in `selected[bar]`.
    fn bar(&self, bar: usize, cx: &mut Context<Self>) -> TabBar {
        TabBar::new(("bar", bar))
            .selected_index(self.selected[bar])
            .on_click(cx.listener(move |this, ix: &usize, _, cx| {
                this.selected[bar] = *ix;
                cx.notify();
            }))
    }
}

impl Render for TabBarVariants {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let variants: Vec<Div> = VARIANTS
            .iter()
            .enumerate()
            .map(|(bar, &(label, variant))| {
                row(
                    label,
                    self.bar(bar, cx).with_variant(variant).children(TABS),
                    cx,
                )
            })
            .collect();

        let icons = self
            .bar(ICON_BAR, cx)
            .underline()
            .child(
                Tab::new()
                    .label("Files")
                    .prefix(Icon::new(IconName::Folder).small()),
            )
            .child(
                Tab::new()
                    .label("Search")
                    .prefix(Icon::new(IconName::Search).small()),
            )
            .child(
                Tab::new()
                    .label("Locked")
                    .prefix(Icon::new(IconName::Lock).small())
                    .disabled(true),
            );

        let sizes =
            h_flex()
                .gap_4()
                .children(SIZES.iter().enumerate().map(|(ix, &(label, size))| {
                    self.bar(SIZE_BARS + ix, cx)
                        .segmented()
                        .with_size(size)
                        .children([label, "Two"])
                }));

        stage(cx).child(
            v_flex()
                .gap_3()
                .children(variants)
                .child(row("With icons", icons, cx))
                .child(row("Sizes", sizes, cx)),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| TabBarVariants {
        selected: [0, 1, 0, 2, 1, 0, 0, 0, 0, 0, 0],
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "tab-bar-variants",
        title: "Tab bar variants",
        subject: Subject::Component("TabBar"),
        size: (680, 420),
        source: include_str!("tab_bar_variants.rs"),
        build,
    }
}
