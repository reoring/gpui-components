//! A Kit `ContextMenu` on an area (`ContextMenuExt::context_menu`): right-click inside it, or
//! long-press on touch, and a `PopupMenu` opens at the pointer with icons, a disabled item, a
//! check item and a separator. Each item reports back to the view, which shows the last choice.
//! The menu opens only from a press and has no open state to set, so a still render shows the
//! area and its hint.

use gc_showcase::gpui_kit::assets::IconName as Lucide;
use gc_showcase::gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gc_showcase::gpui_kit::component::{ActiveTheme as _, IconName, v_flex};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, WeakEntity, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

struct ContextMenuArea {
    last: Option<&'static str>,
    show_grid: bool,
}

impl ContextMenuArea {
    fn choose(&mut self, item: &'static str, cx: &mut Context<Self>) {
        if item == "Show grid" {
            self.show_grid = !self.show_grid;
        }
        self.last = Some(item);
        cx.notify();
    }
}

/// A menu item that reports `label` to the view when clicked.
fn item(label: &'static str, view: &WeakEntity<ContextMenuArea>) -> PopupMenuItem {
    let view = view.clone();
    PopupMenuItem::new(label).on_click(move |_, _, cx| {
        view.update(cx, |view, cx| view.choose(label, cx)).ok();
    })
}

impl Render for ContextMenuArea {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let view = cx.entity().downgrade();
        let show_grid = self.show_grid;
        let status: SharedString = match self.last {
            Some(item) => format!(
                "Last choice: {item}. Grid {}.",
                if show_grid { "on" } else { "off" }
            )
            .into(),
            None => "Nothing chosen yet.".into(),
        };
        stage(cx).child(
            v_flex()
                .gap_3()
                .child(
                    div()
                        .id("canvas")
                        .flex()
                        .items_center()
                        .justify_center()
                        .h_40()
                        .border_1()
                        .border_dashed()
                        .border_color(theme.border)
                        .rounded(theme.radius_lg)
                        .bg(theme.muted)
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child("Right-click here (long-press on touch)")
                        .context_menu(move |menu, _, _| {
                            menu.item(item("Cut", &view).icon(Lucide::Scissors))
                                .item(item("Copy", &view).icon(IconName::Copy))
                                .item(PopupMenuItem::new("Paste").disabled(true))
                                .separator()
                                .item(item("Show grid", &view).checked(show_grid))
                                .item(item("Delete", &view).icon(IconName::Delete))
                        }),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(status),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| ContextMenuArea {
        last: None,
        show_grid: true,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "context-menu-area",
        title: "Context menu area",
        subject: Subject::Component("ContextMenu"),
        size: (520, 340),
        source: include_str!("context_menu_area.rs"),
        build,
    }
}
