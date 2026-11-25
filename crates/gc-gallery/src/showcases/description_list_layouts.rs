//! The Kit's `DescriptionList`: label and value pairs laid out in columns, an item spanning
//! several columns, a separator, and values that are elements (a `Tag`) rather than text. The
//! controls above it hold the list's options in the showcase: the layout (horizontal labels
//! beside values, vertical labels above them), the border, and the column count.

use gc_showcase::gpui_kit::component::button::{Button, ButtonGroup};
use gc_showcase::gpui_kit::component::description_list::{DescriptionItem, DescriptionList};
use gc_showcase::gpui_kit::component::scroll::ScrollableElement as _;
use gc_showcase::gpui_kit::component::switch::Switch;
use gc_showcase::gpui_kit::component::tab::TabBar;
use gc_showcase::gpui_kit::component::tag::Tag;
use gc_showcase::gpui_kit::component::{Selectable as _, Sizable as _, h_flex, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Axis, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Styled as _, Window, div, px,
};
use gc_showcase::{Showcase, Subject, stage};

struct DescriptionListLayouts {
    layout: Axis,
    bordered: bool,
    columns: usize,
}

impl Render for DescriptionListLayouts {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let controls = h_flex()
            .gap_4()
            .child(
                TabBar::new("layout")
                    .segmented()
                    .small()
                    .child("Horizontal")
                    .child("Vertical")
                    .selected_index(match self.layout {
                        Axis::Horizontal => 0,
                        Axis::Vertical => 1,
                    })
                    .on_click(cx.listener(|this, ix: &usize, _, cx| {
                        this.layout = if *ix == 0 {
                            Axis::Horizontal
                        } else {
                            Axis::Vertical
                        };
                        cx.notify();
                    })),
            )
            .child(
                ButtonGroup::new("columns")
                    .small()
                    .children((1..=3).map(|n| {
                        Button::new(n)
                            .label(format!("{n} col"))
                            .selected(n == self.columns)
                    }))
                    .on_click(cx.listener(|this, clicked: &Vec<usize>, _, cx| {
                        if let Some(ix) = clicked.first() {
                            this.columns = ix + 1;
                            cx.notify();
                        }
                    })),
            )
            .child(
                Switch::new("bordered")
                    .label("Bordered")
                    .checked(self.bordered)
                    .on_click(cx.listener(|this, on: &bool, _, cx| {
                        this.bordered = *on;
                        cx.notify();
                    })),
            );

        let list = DescriptionList::new()
            .layout(self.layout)
            .bordered(self.bordered)
            .columns(self.columns)
            .label_width(px(96.))
            .item("Name", "gc-gallery", 1)
            .item("Version", "0.1.0", 1)
            .child(
                DescriptionItem::new("Status").value(
                    h_flex()
                        .child(Tag::success().outline().small().child("Released"))
                        .into_any_element(),
                ),
            )
            .separator()
            .item("License", "MIT OR Apache-2.0", 1)
            .item("Kit", "GPUI Kit 0.8.0", 1)
            .item("Edition", "Rust 2024", 1)
            .item(
                "Summary",
                "Copyable templates and component showcases, viewed live and rendered off screen.",
                3,
            );

        // One column or the vertical layout is taller than the window: the list scrolls.
        stage(cx).child(
            v_flex()
                .size_full()
                .gap_4()
                .child(controls)
                .child(div().id("list").flex_1().overflow_y_scrollbar().child(list)),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| DescriptionListLayouts {
        layout: Axis::Horizontal,
        bordered: true,
        columns: 3,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "description-list-layouts",
        title: "Description list layouts",
        subject: Subject::Component("DescriptionList"),
        size: (760, 300),
        source: include_str!("description_list_layouts.rs"),
        build,
    }
}
