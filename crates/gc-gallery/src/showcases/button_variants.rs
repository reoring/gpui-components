//! Every way to dress a Kit `Button`: the colour variants, the quiet styles, the four sizes, the
//! disabled and loading states, and buttons carrying an icon. Each row is labelled with what it
//! shows, so the first frame is a complete reference sheet. Every live button reports its click
//! on the line at the bottom: the selected button toggles, the caret button opens a menu, and
//! the icon-only buttons name themselves in a tooltip. The disabled and loading buttons ignore
//! the pointer.

use gc_showcase::gpui_kit::component::button::{Button, ButtonVariants as _};
use gc_showcase::gpui_kit::component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gc_showcase::gpui_kit::component::{
    ActiveTheme as _, Disableable as _, IconName, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gc_showcase::gpui_kit::{
    AnyView, App, AppContext as _, Context, Div, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div,
};
use gc_showcase::{Showcase, Subject, stage};

const OPTIONS: [&str; 3] = ["Rename", "Duplicate", "Delete"];

struct ButtonVariants {
    /// What the last click did, shown on the bottom line.
    last: Option<SharedString>,
    /// Whether the "Selected" button is on; clicking it toggles.
    selected: bool,
}

impl ButtonVariants {
    fn record(&mut self, what: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.last = Some(what.into());
        cx.notify();
    }
}

/// One labelled row: the label in a fixed column, the buttons after it.
fn row(label: &'static str, buttons: impl IntoElement, cx: &App) -> Div {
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
        .child(buttons)
}

impl Render for ButtonVariants {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // A button that reports its own name when clicked.
        let live = |id: &'static str, name: &'static str, cx: &Context<Self>| {
            Button::new(id).on_click(cx.listener(move |this, _, _, cx| this.record(name, cx)))
        };
        let view = cx.entity();
        let options = move |menu: PopupMenu, _: &mut Window, _: &mut Context<PopupMenu>| {
            OPTIONS.iter().fold(menu, |menu, &option| {
                let view = view.clone();
                menu.item(PopupMenuItem::new(option).on_click(move |_, _, cx| {
                    view.update(cx, |this, cx| {
                        this.record(format!("Options › {option}"), cx)
                    })
                }))
            })
        };
        let status: SharedString = match &self.last {
            Some(last) => format!("Clicked: {last}").into(),
            None => "Click a button".into(),
        };

        stage(cx).child(
            v_flex()
                .gap_4()
                .child(row(
                    "Variants",
                    h_flex()
                        .gap_3()
                        .child(live("default", "Default", cx).label("Default"))
                        .child(live("primary", "Primary", cx).primary().label("Primary"))
                        .child(
                            live("secondary", "Secondary", cx)
                                .secondary()
                                .label("Secondary"),
                        )
                        .child(live("danger", "Danger", cx).danger().label("Danger"))
                        .child(live("success", "Success", cx).success().label("Success"))
                        .child(live("warning", "Warning", cx).warning().label("Warning"))
                        .child(live("info", "Info", cx).info().label("Info")),
                    cx,
                ))
                .child(row(
                    "Styles",
                    h_flex()
                        .gap_3()
                        .child(live("outline", "Outline", cx).outline().label("Outline"))
                        .child(live("ghost", "Ghost", cx).ghost().label("Ghost"))
                        .child(live("link", "Link", cx).link().label("Link"))
                        .child(live("text", "Text", cx).text().label("Text")),
                    cx,
                ))
                .child(row(
                    "Sizes",
                    h_flex()
                        .gap_3()
                        .child(
                            live("xsmall", "XSmall", cx)
                                .primary()
                                .xsmall()
                                .label("XSmall"),
                        )
                        .child(live("small", "Small", cx).primary().small().label("Small"))
                        .child(live("medium", "Medium", cx).primary().label("Medium"))
                        .child(live("large", "Large", cx).primary().large().label("Large")),
                    cx,
                ))
                .child(row(
                    "States",
                    h_flex()
                        .gap_3()
                        .child(Button::new("disabled").label("Disabled").disabled(true))
                        .child(
                            Button::new("disabled-primary")
                                .primary()
                                .label("Disabled")
                                .disabled(true),
                        )
                        // `loading` swaps the button's icon for a spinner; without an icon
                        // the button only dims.
                        .child(
                            Button::new("loading")
                                .primary()
                                .icon(IconName::Check)
                                .label("Saving")
                                .loading(true),
                        )
                        .child(
                            Button::new("selected")
                                .outline()
                                .label("Selected")
                                .selected(self.selected)
                                .toggled(self.selected)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.selected = !this.selected;
                                    let state = if this.selected { "on" } else { "off" };
                                    this.record(format!("Selected, now {state}"), cx);
                                })),
                        ),
                    cx,
                ))
                .child(row(
                    "With icon",
                    h_flex()
                        .gap_3()
                        .child(
                            live("new", "New file", cx)
                                .primary()
                                .icon(IconName::Plus)
                                .label("New file"),
                        )
                        .child(
                            live("copy", "Copy", cx)
                                .outline()
                                .icon(IconName::Copy)
                                .label("Copy"),
                        )
                        .child(
                            Button::new("menu")
                                .outline()
                                .label("Options")
                                .dropdown_caret(true)
                                .dropdown_menu(options),
                        )
                        .child(
                            live("search", "Search", cx)
                                .outline()
                                .icon(IconName::Search)
                                .tooltip("Search"),
                        )
                        .child(
                            live("settings", "Settings", cx)
                                .ghost()
                                .icon(IconName::Settings)
                                .tooltip("Settings"),
                        ),
                    cx,
                ))
                .child(
                    div()
                        .pl_24()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(status),
                ),
        )
    }
}

fn build(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|_| ButtonVariants {
        last: None,
        selected: true,
    })
    .into()
}

pub fn showcase() -> Showcase {
    Showcase {
        id: "button-variants",
        title: "Button variants",
        subject: Subject::Component("Button"),
        size: (740, 308),
        source: include_str!("button_variants.rs"),
        build,
    }
}
