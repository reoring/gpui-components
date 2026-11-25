//! The Kit's `Icon`: the four `Sizable` sizes, colours taken from the theme through
//! `text_color`, and a grid of named Lucide icons (`gpui_kit::assets::IconName`, the full set the
//! hosts register). Click an icon in the grid to select it; the preview shows it large with its
//! name, so the name to write in code is one click away.

use gc_showcase::gpui_kit::assets::IconName;
use gc_showcase::gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::prelude::FluentBuilder as _;
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const GRID: [IconName; 24] = [
    IconName::House,
    IconName::Search,
    IconName::Inbox,
    IconName::Mail,
    IconName::Bell,
    IconName::Calendar,
    IconName::Clock,
    IconName::User,
    IconName::Folder,
    IconName::File,
    IconName::Image,
    IconName::Code,
    IconName::Terminal,
    IconName::GitBranch,
    IconName::Database,
    IconName::Package,
    IconName::Settings,
    IconName::Lock,
    IconName::Key,
    IconName::Shield,
    IconName::Star,
    IconName::Heart,
    IconName::Sparkles,
    IconName::Rocket,
];

const COLUMNS: usize = 8;

struct IconGallery {
    selected: usize,
}

/// One labelled row: the label in a fixed column, the content after it.
fn row(label: &'static str, content: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .gap_4()
        .child(
            div()
                .w_20()
                .flex_none()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(label),
        )
        .child(content)
}

impl Render for IconGallery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();

        let sizes = h_flex()
            .gap_5()
            .items_center()
            .child(Icon::new(IconName::Star).xsmall())
            .child(Icon::new(IconName::Star).small())
            .child(Icon::new(IconName::Star))
            .child(Icon::new(IconName::Star).large())
            .child(Icon::new(IconName::Star).size_8());

        let colours = h_flex().gap_5().children(
            [
                theme.foreground,
                theme.muted_foreground,
                theme.primary,
                theme.info,
                theme.success,
                theme.warning,
                theme.danger,
            ]
            .map(|colour| Icon::new(IconName::Heart).large().text_color(colour)),
        );

        let grid = v_flex()
            .gap_1()
            .children(GRID.chunks(COLUMNS).enumerate().map(|(r, icons)| {
                h_flex()
                    .gap_1()
                    .children(icons.iter().enumerate().map(|(c, icon)| {
                        let ix = r * COLUMNS + c;
                        let selected = ix == self.selected;
                        div()
                            .id(("icon", ix))
                            .size_9()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(theme.radius)
                            .cursor_pointer()
                            // The selection is filled with the primary colour so that hovering
                            // another cell never looks more selected than the selected one. The
                            // hover style stays registered on the selected cell too (empty), so
                            // GPUI keeps its hover state current when the selection moves.
                            .when(selected, |cell| {
                                cell.bg(theme.primary).text_color(theme.primary_foreground)
                            })
                            .hover(move |cell| {
                                if selected {
                                    cell
                                } else {
                                    cell.bg(theme.secondary_hover)
                                }
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.selected = ix;
                                cx.notify();
                            }))
                            .child(Icon::new(*icon))
                    }))
            }));

        let picked = GRID[self.selected];
        let preview = v_flex()
            .w_40()
            .h_full()
            .items_center()
            .justify_center()
            .gap_2()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .child(Icon::new(picked).size_12())
            .child(div().text_sm().child(format!("IconName::{picked:?}")));

        stage(cx).child(
            v_flex()
                .gap_5()
                .child(row("Sizes", sizes, cx))
                .child(row("Colours", colours, cx))
                .child(row("Named", h_flex().gap_4().child(grid).child(preview), cx).items_start()),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| IconGallery { selected: 21 }).into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "icon-gallery",
        title: "Icon gallery",
        subject: Subject::Component("Icon"),
        size: (640, 290),
        source: include_str!("icon_gallery.rs"),
        build,
    }
}
